//! MySQL's tree plan, the form `EXPLAIN ANALYZE` prints: one step per line, indented under the step it
//! feeds, with the estimate and the run in parentheses.
//!
//! `-> Table scan on o  (cost=3973 rows=39329) (actual time=0.495..5.21 rows=40000 loops=1)`

use super::model::PlanNode;
use super::parsed::ParsedPlan;

const ARROW: &str = "-> ";
/// Spaces a step is indented under its parent.
const INDENT: usize = 4;

/// Reads the tree; `None` when no line is a step.
pub fn parse(tree: &str) -> Option<ParsedPlan> {
    // The steps still open, each with its depth; a line closes every step at its depth or deeper.
    let mut open: Vec<(usize, PlanNode)> = Vec::new();
    let mut roots = Vec::new();
    for line in tree.lines() {
        let Some((indent, text)) = line.split_once(ARROW) else {
            continue;
        };
        if !indent.trim().is_empty() {
            continue;
        }
        let depth = indent.len() / INDENT;
        close(&mut open, &mut roots, depth);
        open.push((depth, step(text.trim())));
    }
    close(&mut open, &mut roots, 0);
    let root = single_root(roots)?;
    Some(ParsedPlan {
        total_cost: root.cost,
        execution_ms: root.actual_ms,
        root: Some(root),
        planning_ms: None,
        own_costs: false,
    })
}

/// Attaches every open step at `depth` or deeper to the step above it.
fn close(open: &mut Vec<(usize, PlanNode)>, roots: &mut Vec<PlanNode>, depth: usize) {
    while let Some((last_depth, _)) = open.last() {
        if *last_depth < depth {
            return;
        }
        let Some((_, node)) = open.pop() else {
            return;
        };
        match open.last_mut() {
            Some((_, parent)) => parent.children.push(node),
            None => roots.push(node),
        }
    }
}

fn single_root(mut roots: Vec<PlanNode>) -> Option<PlanNode> {
    if roots.len() > 1 {
        return Some(PlanNode {
            operation: "Query".into(),
            children: roots,
            ..PlanNode::default()
        });
    }
    roots.pop()
}

fn step(text: &str) -> PlanNode {
    let (text, run) = split_group(text, "(actual time=");
    let (text, never_ran) = match text.strip_suffix("(never executed)") {
        Some(rest) => (rest.trim_end(), true),
        None => (text, false),
    };
    let (description, estimate) = split_group(text, "(cost=");
    let loops = run.and_then(|run| field(run, "loops="));
    // "actual time=first row..last row" of one run, in milliseconds.
    let last_row_ms = run
        .and_then(|run| run.split_whitespace().next())
        .and_then(|times| times.split_once("..").map(|(_, last)| last))
        .and_then(|last| last.parse::<f64>().ok());
    let mut node = described(description.trim());
    node.cost = estimate.and_then(|estimate| estimate.split_whitespace().next()?.parse().ok());
    node.estimated_rows = estimate.and_then(|estimate| field(estimate, "rows="));
    node.actual_rows = run.and_then(|run| field(run, "rows="));
    node.actual_ms = last_row_ms.map(|ms| ms * loops.unwrap_or(1.0));
    node.loops = loops;
    if never_ran {
        node.loops = Some(0.0);
        node.actual_rows = Some(0.0);
        node.actual_ms = Some(0.0);
    }
    node
}

/// `text` without its last group opening with `opening`, and what the group holds.
fn split_group<'a>(text: &'a str, opening: &str) -> (&'a str, Option<&'a str>) {
    let Some(start) = text.rfind(opening) else {
        return (text, None);
    };
    let inside = &text[start + opening.len()..];
    let Some(end) = inside.find(')') else {
        return (text, None);
    };
    if !inside[end + 1..].trim().is_empty() {
        return (text, None);
    }
    (text[..start].trim_end(), Some(&inside[..end]))
}

/// The number after `name` among space-separated `name=value` pairs.
fn field(group: &str, name: &str) -> Option<f64> {
    group
        .split_whitespace()
        .find_map(|pair| pair.strip_prefix(name))
        .and_then(|value| value.parse().ok())
}

/// The step's name and what it works on: `Filter: (…)`, `Sort: o.total DESC`,
/// `Index lookup on c using PRIMARY (id=o.customer_id)`, `Table scan on o`.
fn described(description: &str) -> PlanNode {
    // A colon further in belongs to a condition (`… over (name = 'a: b')`), not to the step's name.
    let named = description
        .split_once(": ")
        .filter(|(operation, _)| !operation.contains(" on ") && !operation.contains('('));
    if let Some((operation, rest)) = named {
        let rest = Some(rest.trim().to_owned());
        let is_filter = operation.eq_ignore_ascii_case("Filter");
        return PlanNode {
            operation: operation.to_owned(),
            filter: rest.clone().filter(|_| is_filter),
            detail: rest.filter(|_| !is_filter),
            ..PlanNode::default()
        };
    }
    let Some((operation, target)) = description.split_once(" on ") else {
        return PlanNode {
            operation: description.to_owned(),
            ..PlanNode::default()
        };
    };
    let (table, rest) = target.split_once(' ').unwrap_or((target, ""));
    let (index, condition) = match rest.trim().strip_prefix("using ") {
        Some(using) => {
            let (index, condition) = using.split_once(' ').unwrap_or((using, ""));
            (Some(index.to_owned()), condition)
        }
        None => (None, rest),
    };
    let condition = condition.trim();
    let condition = condition.strip_prefix("over ").unwrap_or(condition);
    PlanNode {
        operation: operation.to_owned(),
        full_scan: operation.eq_ignore_ascii_case("Table scan"),
        table: Some(table.to_owned()),
        index,
        condition: Some(condition.to_owned()).filter(|condition| !condition.is_empty()),
        ..PlanNode::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANALYZE: &str = include_str!("fixtures/mysql-analyze.txt");

    #[test]
    fn the_tree_reads_by_its_indentation() {
        let plan = parse(ANALYZE).unwrap();
        assert!(!plan.own_costs);
        assert_eq!(plan.total_cost, Some(8889.0));
        assert_eq!(plan.execution_ms, Some(11.9));
        let join = plan.root.unwrap();
        assert_eq!(join.operation, "Nested loop inner join");
        assert_eq!(join.estimated_rows, Some(39329.0));
        assert_eq!(join.actual_rows, Some(800.0));

        let [sort, lookup] = join.children.as_slice() else {
            panic!("two inputs: {join:?}");
        };
        assert_eq!(sort.operation, "Sort");
        assert_eq!(sort.detail.as_deref(), Some("o.total DESC"));
        let filter = &sort.children[0];
        assert_eq!(filter.operation, "Filter");
        assert_eq!(filter.filter.as_deref(), Some("(o.`status` = 'refunded')"));
        let scan = &filter.children[0];
        assert_eq!(scan.operation, "Table scan");
        assert_eq!(scan.table.as_deref(), Some("o"));
        assert!(scan.full_scan);
        assert_eq!(scan.actual_rows, Some(40000.0));
        assert_eq!(scan.actual_ms, Some(5.21));

        assert_eq!(lookup.operation, "Single-row index lookup");
        assert_eq!(lookup.table.as_deref(), Some("c"));
        assert_eq!(lookup.index.as_deref(), Some("PRIMARY"));
        assert_eq!(lookup.condition.as_deref(), Some("(id=o.customer_id)"));
        assert_eq!(lookup.loops, Some(800.0));
        // 466e-6 ms a run, 800 runs.
        assert!((lookup.actual_ms.unwrap() - 0.3728).abs() < 1e-9);
    }

    #[test]
    fn a_range_scan_keeps_its_range_as_the_condition() {
        let tree = "-> Index range scan on o using idx_total over (10 < total)  (cost=2.1 rows=4)";
        let scan = parse(tree).unwrap().root.unwrap();
        assert_eq!(scan.operation, "Index range scan");
        assert_eq!(scan.index.as_deref(), Some("idx_total"));
        assert_eq!(scan.condition.as_deref(), Some("(10 < total)"));
        assert_eq!(scan.cost, Some(2.1));
        assert_eq!(scan.actual_rows, None);
    }

    #[test]
    fn a_step_that_never_ran_has_no_rows_and_no_time() {
        let tree = "-> Limit: 0 row(s)  (cost=1 rows=0) (never executed)\n    \
                    -> Table scan on t  (cost=1 rows=3) (never executed)";
        let limit = parse(tree).unwrap().root.unwrap();
        assert_eq!(limit.operation, "Limit");
        assert_eq!(limit.detail.as_deref(), Some("0 row(s)"));
        assert_eq!(limit.loops, Some(0.0));
        assert_eq!(limit.children[0].actual_ms, Some(0.0));
    }

    #[test]
    fn text_that_is_not_a_tree_is_not_read() {
        assert_eq!(parse(""), None);
        assert_eq!(parse(r#"{"query_block": {}}"#), None);
    }
}
