//! The JSON plans of MySQL (`EXPLAIN FORMAT=JSON`) and MariaDB (`EXPLAIN FORMAT=JSON`, and
//! `ANALYZE FORMAT=JSON` with its `r_` run-time fields).
//!
//! Both nest the plan as objects named after what they do (`ordering_operation`, `nested_loop`, `filesort`,
//! `table`), and the two servers and their versions name them differently. So nothing here lists the
//! operations: any object that leads to a table becomes a step named after its key, and the rest (cost
//! details, engine statistics) is left out.

use serde_json::{Map, Value};

use super::model::PlanNode;
use super::parsed::{ParsedPlan, number, text};

/// Reads the JSON document; `None` when it is not a plan.
pub fn parse(json: &str) -> Option<ParsedPlan> {
    let document: Value = serde_json::from_str(json).ok()?;
    let block = document.get("query_block")?.as_object()?;
    let root = PlanNode {
        children: steps(block),
        ..operation_node("query_block", block)
    };
    let planning_ms = document
        .get("query_optimization")
        .and_then(|optimization| number(optimization.get("r_total_time_ms")));
    Some(ParsedPlan {
        total_cost: root.cost,
        execution_ms: root.actual_ms,
        root: Some(root),
        planning_ms,
        own_costs: true,
    })
}

/// The steps found under the keys of `object`, in the order the server wrote them.
fn steps(object: &Map<String, Value>) -> Vec<PlanNode> {
    object
        .iter()
        .filter_map(|(key, value)| match value {
            Value::Object(inner) => step(key, inner),
            Value::Array(items) => list(key, items),
            _ => None,
        })
        .collect()
}

/// One named object: a table, or an operation over the steps inside it. `None` for an object that leads to
/// no table, which is a detail of its parent and not a step.
fn step(key: &str, inner: &Map<String, Value>) -> Option<PlanNode> {
    if key == "table" {
        return Some(table(inner));
    }
    let children = steps(inner);
    if children.is_empty() {
        return None;
    }
    Some(PlanNode {
        children,
        ..operation_node(key, inner)
    })
}

/// A named list (`nested_loop`, `query_specifications`): one operation over the steps of its items.
fn list(key: &str, items: &[Value]) -> Option<PlanNode> {
    let children: Vec<PlanNode> = items
        .iter()
        .filter_map(Value::as_object)
        .flat_map(steps)
        .collect();
    if children.is_empty() {
        return None;
    }
    Some(PlanNode {
        operation: operation_name(key),
        children,
        ..PlanNode::default()
    })
}

fn operation_node(key: &str, inner: &Map<String, Value>) -> PlanNode {
    let cost_info = inner.get("cost_info");
    let cost = number(inner.get("cost"))
        .or_else(|| number(cost_info.and_then(|info| info.get("query_cost"))))
        .or_else(|| number(cost_info.and_then(|info| info.get("sort_cost"))));
    PlanNode {
        operation: operation_name(key),
        detail: operation_detail(inner),
        cost,
        actual_rows: number(inner.get("r_output_rows")).or_else(|| number(inner.get("r_rows"))),
        actual_ms: number(inner.get("r_total_time_ms")),
        loops: number(inner.get("r_loops")),
        ..PlanNode::default()
    }
}

fn table(inner: &Map<String, Value>) -> PlanNode {
    let access = text(inner.get("access_type"));
    let examined =
        number(inner.get("rows_examined_per_scan")).or_else(|| number(inner.get("rows")));
    let kept = number(inner.get("filtered")).map(|percent| percent / 100.0);
    let filter = text(inner.get("attached_condition"));
    let cost_info = inner.get("cost_info");
    let cost = number(inner.get("cost")).or_else(|| {
        let read = number(cost_info.and_then(|info| info.get("read_cost")))?;
        let eval = number(cost_info.and_then(|info| info.get("eval_cost"))).unwrap_or(0.0);
        Some(read + eval)
    });
    // MariaDB reports the rows it read and the share its condition kept; the step returned their product.
    let actual_rows = number(inner.get("r_rows")).map(|rows| {
        let kept = number(inner.get("r_filtered")).map_or(1.0, |percent| percent / 100.0);
        (rows * kept).round()
    });
    let table_ms = number(inner.get("r_table_time_ms"));
    let other_ms = number(inner.get("r_other_time_ms"));
    PlanNode {
        operation: access_name(access.as_deref(), inner),
        full_scan: access.as_deref() == Some("ALL"),
        table: text(inner.get("table_name")),
        index: text(inner.get("key")),
        condition: text(inner.get("index_condition")).or_else(|| lookup(inner)),
        estimated_rows: examined.map(|rows| (rows * kept.unwrap_or(1.0)).round()),
        // A filter the planner says keeps every row was not estimated at all.
        filtered_rows: match (examined, kept, &filter) {
            (Some(rows), Some(kept), Some(_)) if kept < 1.0 => Some(rows * kept),
            _ => None,
        },
        filter,
        cost,
        actual_rows,
        actual_ms: table_ms.map(|ms| ms + other_ms.unwrap_or(0.0)),
        loops: number(inner.get("r_loops")),
        children: steps(inner),
        ..PlanNode::default()
    }
}

/// What an index lookup compares its key with: `id = oxbow.o.customer_id`.
fn lookup(inner: &Map<String, Value>) -> Option<String> {
    let strings = |key: &str| -> Option<Vec<&str>> {
        let items = inner.get(key)?.as_array()?;
        Some(items.iter().filter_map(Value::as_str).collect())
    };
    let references = strings("ref")?;
    let parts = strings("used_key_parts")?;
    if references.is_empty() || parts.len() < references.len() {
        return None;
    }
    let pairs: Vec<String> = parts
        .iter()
        .zip(&references)
        .map(|(part, reference)| format!("{part} = {reference}"))
        .collect();
    Some(pairs.join(" AND "))
}

/// The access type in words; one this does not know keeps the server's spelling.
fn access_name(access: Option<&str>, inner: &Map<String, Value>) -> String {
    let name = match access {
        Some("ALL") => "Full Table Scan",
        Some("index") => "Full Index Scan",
        Some("range") => "Index Range Scan",
        Some("ref") => "Index Lookup",
        Some("ref_or_null") => "Index Lookup or NULL",
        Some("eq_ref") => "Unique Index Lookup",
        Some("const" | "system") => "Constant Row",
        Some("index_merge") => "Index Merge",
        Some("fulltext") => "Full-Text Search",
        Some("unique_subquery") => "Unique Subquery Lookup",
        Some("index_subquery") => "Subquery Index Lookup",
        Some(other) => return other.to_owned(),
        // A query without tables: MySQL says why in `message` ("No tables used").
        None => return text(inner.get("message")).unwrap_or_else(|| "Table".into()),
    };
    name.to_owned()
}

/// `ordering_operation` as "Sort", `nested_loop` as "Nested Loop": the key in title case, with the two
/// MySQL names that say little on their own replaced.
fn operation_name(key: &str) -> String {
    match key {
        "ordering_operation" => return "Sort".into(),
        "grouping_operation" => return "Group".into(),
        _ => {}
    }
    key.split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            let first = letters.next().map(|letter| letter.to_ascii_uppercase());
            first.into_iter().chain(letters).collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn operation_detail(inner: &Map<String, Value>) -> Option<String> {
    if let Some(key) = text(inner.get("sort_key")) {
        return Some(key);
    }
    let uses = |key: &str| inner.get(key).and_then(Value::as_bool) == Some(true);
    let parts: Vec<&str> = [
        ("using_temporary_table", "temporary table"),
        ("using_filesort", "filesort"),
    ]
    .into_iter()
    .filter(|(key, _)| uses(key))
    .map(|(_, label)| label)
    .collect();
    if parts.is_empty() {
        return None;
    }
    Some(format!("Using {}", parts.join(" and ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MYSQL: &str = include_str!("fixtures/mysql-join.json");
    const MARIADB: &str = include_str!("fixtures/mariadb-join.json");
    const MARIADB_ANALYZE: &str = include_str!("fixtures/mariadb-analyze.json");

    #[test]
    fn a_mysql_plan_reads_as_operations_over_its_tables() {
        let plan = parse(MYSQL).unwrap();
        assert_eq!(plan.total_cost, Some(9282.56));
        assert!(plan.own_costs);
        let block = plan.root.unwrap();
        assert_eq!(block.operation, "Query Block");

        let sort = &block.children[0];
        assert_eq!(sort.operation, "Sort");
        assert_eq!(sort.detail.as_deref(), Some("Using filesort"));
        assert_eq!(sort.cost, Some(3932.9));

        let nested = &sort.children[0];
        assert_eq!(nested.operation, "Nested Loop");
        let [orders, customers] = nested.children.as_slice() else {
            panic!("two tables: {nested:?}");
        };
        assert_eq!(orders.operation, "Full Table Scan");
        assert!(orders.full_scan);
        assert_eq!(orders.table.as_deref(), Some("o"));
        assert_eq!(
            orders.filter.as_deref(),
            Some("(`oxbow`.`o`.`status` = 'refunded')")
        );
        assert_eq!(orders.estimated_rows, Some(3933.0));
        assert_eq!(orders.filtered_rows, Some(3932.9));
        assert_eq!(orders.cost, Some(3579.86 + 393.29));

        assert_eq!(customers.operation, "Unique Index Lookup");
        assert_eq!(customers.index.as_deref(), Some("PRIMARY"));
        assert_eq!(
            customers.condition.as_deref(),
            Some("id = oxbow.o.customer_id")
        );
        assert!(!customers.full_scan);
    }

    #[test]
    fn a_mariadb_plan_reads_through_its_own_nesting() {
        let block = parse(MARIADB).unwrap().root.unwrap();
        assert_eq!(block.cost, Some(69.64532376));
        let nested = &block.children[0];
        let sorted = &nested.children[0];
        assert_eq!(sorted.operation, "Read Sorted File");
        let filesort = &sorted.children[0];
        assert_eq!(filesort.operation, "Filesort");
        assert_eq!(filesort.detail.as_deref(), Some("o.total desc"));
        let orders = &filesort.children[0];
        assert_eq!(orders.operation, "Full Table Scan");
        assert_eq!(orders.estimated_rows, Some(40255.0));
        // "filtered: 100" beside a condition means the planner did not estimate it.
        assert_eq!(orders.filtered_rows, None);
        assert_eq!(orders.cost, Some(6.7091878));
        assert_eq!(nested.children[1].operation, "Unique Index Lookup");
    }

    #[test]
    fn a_mariadb_analyze_adds_real_rows_times_and_loops() {
        let plan = parse(MARIADB_ANALYZE).unwrap();
        assert_eq!(plan.planning_ms, Some(0.063249117));
        assert_eq!(plan.execution_ms, Some(4.468516664));
        let block = plan.root.unwrap();
        let nested = &block.children[0];
        let filesort = &nested.children[0].children[0];
        assert_eq!(filesort.actual_ms, Some(4.212550164));
        assert_eq!(filesort.actual_rows, Some(800.0));
        let orders = &filesort.children[0];
        // 40,000 rows read, 2% kept by the condition.
        assert_eq!(orders.actual_rows, Some(800.0));
        assert_eq!(orders.actual_ms, Some(2.365567181 + 1.84305083));
        let customers = &nested.children[1];
        assert_eq!(customers.loops, Some(800.0));
        assert_eq!(customers.actual_rows, Some(1.0));
    }

    #[test]
    fn details_that_lead_to_no_table_are_not_steps() {
        let json = r#"{"query_block": {"select_id": 1, "cost_info": {"query_cost": "1.00"},
            "table": {"table_name": "t", "access_type": "ALL", "rows_examined_per_scan": 3,
            "cost_info": {"read_cost": "0.25", "eval_cost": "0.30"}, "used_columns": ["id"]}}}"#;
        let block = parse(json).unwrap().root.unwrap();
        assert_eq!(block.children.len(), 1);
        assert!(block.children[0].children.is_empty());
    }

    #[test]
    fn a_query_without_tables_shows_the_servers_message() {
        let json = r#"{"query_block": {"select_id": 1, "table": {"message": "No tables used"}}}"#;
        let block = parse(json).unwrap().root.unwrap();
        assert_eq!(block.children[0].operation, "No tables used");
    }

    #[test]
    fn text_that_is_not_a_plan_is_not_read() {
        assert_eq!(parse("-> Table scan on t"), None);
        assert_eq!(parse(r#"{"rows": 1}"#), None);
    }
}
