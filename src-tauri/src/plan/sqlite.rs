//! SQLite's `EXPLAIN QUERY PLAN`: one row per step, with its id, its parent's id and a line of text. It has
//! no rows, costs or times, so the tree only says what each step does.
//!
//! `SEARCH o USING INDEX plan_orders_status (status=?)`, `SCAN c`, `USE TEMP B-TREE FOR ORDER BY`

use std::fmt::Write;

use super::model::PlanNode;
use super::parsed::ParsedPlan;

/// One row of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRow {
    pub id: i64,
    /// 0 for a step at the top.
    pub parent: i64,
    pub detail: String,
}

/// Builds the tree from the rows; `None` when there are none.
pub fn parse(rows: &[PlanRow]) -> Option<ParsedPlan> {
    let mut roots = children_of(rows, 0);
    let root = if roots.len() == 1 {
        roots.pop()?
    } else if roots.is_empty() {
        return None;
    } else {
        PlanNode {
            operation: "Query".into(),
            children: roots,
            ..PlanNode::default()
        }
    };
    Some(ParsedPlan {
        root: Some(root),
        ..ParsedPlan::default()
    })
}

/// The rows as the `sqlite3` shell draws them, for Copy.
pub fn raw_text(rows: &[PlanRow]) -> String {
    let mut text = String::from("QUERY PLAN\n");
    draw(rows, 0, "", &mut text);
    text
}

fn draw(rows: &[PlanRow], parent: i64, prefix: &str, text: &mut String) {
    let steps: Vec<&PlanRow> = rows.iter().filter(|row| row.parent == parent).collect();
    for (position, row) in steps.iter().enumerate() {
        let last = position + 1 == steps.len();
        let (branch, below) = if last { ("`--", "   ") } else { ("|--", "|  ") };
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "{prefix}{branch}{}", row.detail);
        // SQLite numbers some steps 0, which would make a step its own parent.
        if row.id != parent {
            draw(rows, row.id, &format!("{prefix}{below}"), text);
        }
    }
}

fn children_of(rows: &[PlanRow], parent: i64) -> Vec<PlanNode> {
    rows.iter()
        .filter(|row| row.parent == parent && row.id != parent)
        .map(|row| PlanNode {
            children: children_of(rows, row.id),
            ..step(&row.detail)
        })
        .collect()
}

/// `SCAN` and `SEARCH` name a table and maybe an index; anything else is shown as SQLite wrote it.
fn step(detail: &str) -> PlanNode {
    let (verb, rest) = detail.split_once(' ').unwrap_or((detail, ""));
    let searches = verb == "SEARCH";
    if !searches && verb != "SCAN" {
        return PlanNode {
            operation: detail.to_owned(),
            ..PlanNode::default()
        };
    }
    // Before 3.36 the table's name follows the word TABLE.
    let rest = rest.strip_prefix("TABLE ").unwrap_or(rest);
    let (target, access) = match rest.split_once(" USING ") {
        Some((target, access)) => (target, Some(access)),
        None => (rest, None),
    };
    let (table, alias) = match target.split_once(" AS ") {
        Some((table, alias)) => (table, Some(alias.trim().to_owned())),
        None => (target, None),
    };
    let (index, condition) = access.map_or((None, None), index_and_condition);
    let operation = match (searches, &index) {
        (true, _) => "Search",
        (false, Some(_)) => "Index Scan",
        (false, None) => "Scan",
    };
    PlanNode {
        operation: operation.to_owned(),
        // A subquery or a table function is scanned too, but it is not a table to index.
        full_scan: !searches && access.is_none() && !table.contains(['(', ' ']),
        table: Some(table.trim().to_owned()),
        alias,
        index,
        condition,
        ..PlanNode::default()
    }
}

/// `INDEX idx (a=? AND b>?)`, `COVERING INDEX idx`, `INTEGER PRIMARY KEY (rowid=?)`.
fn index_and_condition(access: &str) -> (Option<String>, Option<String>) {
    let (how, condition) = match access.split_once(" (") {
        Some((how, condition)) => (how, Some(format!("({condition}"))),
        None => (access, None),
    };
    let index = how
        .strip_prefix("COVERING INDEX ")
        .or_else(|| how.strip_prefix("INDEX "))
        .unwrap_or(how);
    (Some(index.trim().to_owned()), condition)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, parent: i64, detail: &str) -> PlanRow {
        PlanRow {
            id,
            parent,
            detail: detail.into(),
        }
    }

    /// `SELECT … FROM plan_orders o JOIN plan_customers c … WHERE o.status = ? ORDER BY o.total DESC`,
    /// with an index on `status`: the rows SQLite 3.51 returns.
    fn join() -> Vec<PlanRow> {
        vec![
            row(5, 0, "SEARCH o USING INDEX plan_orders_status (status=?)"),
            row(10, 0, "SEARCH c USING INTEGER PRIMARY KEY (rowid=?)"),
            row(18, 0, "USE TEMP B-TREE FOR ORDER BY"),
        ]
    }

    /// A `UNION` whose second branch filters by a subquery: the rows SQLite 3.51 returns.
    fn compound() -> Vec<PlanRow> {
        vec![
            row(1, 0, "COMPOUND QUERY"),
            row(2, 1, "LEFT-MOST SUBQUERY"),
            row(5, 2, "SCAN plan_orders"),
            row(16, 1, "UNION USING TEMP B-TREE"),
            row(18, 16, "SCAN plan_orders"),
            row(23, 16, "LIST SUBQUERY 2"),
            row(26, 23, "SCAN plan_customers"),
            row(34, 23, "CREATE BLOOM FILTER"),
        ]
    }

    #[test]
    fn steps_at_the_top_share_a_root() {
        let plan = parse(&join()).unwrap();
        assert_eq!(plan.total_cost, None);
        let root = plan.root.unwrap();
        assert_eq!(root.operation, "Query");
        let [orders, customers, sort] = root.children.as_slice() else {
            panic!("three steps: {root:?}");
        };
        assert_eq!(orders.operation, "Search");
        assert_eq!(orders.table.as_deref(), Some("o"));
        assert_eq!(orders.index.as_deref(), Some("plan_orders_status"));
        assert_eq!(orders.condition.as_deref(), Some("(status=?)"));
        assert!(!orders.full_scan);
        assert_eq!(customers.index.as_deref(), Some("INTEGER PRIMARY KEY"));
        assert_eq!(sort.operation, "USE TEMP B-TREE FOR ORDER BY");
        assert_eq!(sort.table, None);
    }

    #[test]
    fn steps_nest_under_their_parent() {
        let root = parse(&compound()).unwrap().root.unwrap();
        assert_eq!(root.operation, "COMPOUND QUERY");
        let scan = &root.children[0].children[0];
        assert_eq!(scan.operation, "Scan");
        assert_eq!(scan.table.as_deref(), Some("plan_orders"));
        assert!(scan.full_scan);
        let subquery = &root.children[1].children[1];
        assert_eq!(subquery.operation, "LIST SUBQUERY 2");
        assert_eq!(
            subquery.children[0].table.as_deref(),
            Some("plan_customers")
        );
    }

    #[test]
    fn older_and_less_common_spellings_still_name_their_table() {
        let old = step("SCAN TABLE orders AS o");
        assert_eq!(old.table.as_deref(), Some("orders"));
        assert_eq!(old.alias.as_deref(), Some("o"));
        assert!(old.full_scan);

        let covering = step("SCAN orders USING COVERING INDEX orders_status");
        assert_eq!(covering.operation, "Index Scan");
        assert_eq!(covering.index.as_deref(), Some("orders_status"));
        assert!(!covering.full_scan);

        assert!(!step("SCAN (subquery-2)").full_scan);
    }

    #[test]
    fn the_raw_text_is_drawn_like_the_shell_draws_it() {
        assert_eq!(
            raw_text(&compound()),
            "QUERY PLAN\n\
             `--COMPOUND QUERY\n   \
                |--LEFT-MOST SUBQUERY\n   \
                |  `--SCAN plan_orders\n   \
                `--UNION USING TEMP B-TREE\n      \
                   |--SCAN plan_orders\n      \
                   `--LIST SUBQUERY 2\n         \
                      |--SCAN plan_customers\n         \
                      `--CREATE BLOOM FILTER\n"
        );
    }

    #[test]
    fn no_rows_is_no_plan() {
        assert_eq!(parse(&[]), None);
    }
}
