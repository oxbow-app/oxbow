//! PostgreSQL's `EXPLAIN (FORMAT JSON)`, with or without `ANALYZE`.

use serde_json::{Map, Value};

use super::model::PlanNode;
use super::parsed::{ParsedPlan, number, text};

/// What a node looks rows up or joins them by, most specific first.
const CONDITION_KEYS: [&str; 5] = [
    "Index Cond",
    "Hash Cond",
    "Merge Cond",
    "Recheck Cond",
    "TID Cond",
];
const FILTER_KEYS: [&str; 2] = ["Join Filter", "Filter"];
const DETAIL_KEYS: [&str; 3] = ["Sort Key", "Group Key", "Presorted Key"];

/// Reads the JSON document; `None` when it is not a plan.
pub fn parse(json: &str) -> Option<ParsedPlan> {
    let document: Value = serde_json::from_str(json).ok()?;
    let statement = document.as_array()?.first()?.as_object()?;
    let root = node(statement.get("Plan")?.as_object()?);
    Some(ParsedPlan {
        total_cost: root.cost,
        root: Some(root),
        planning_ms: number(statement.get("Planning Time")),
        execution_ms: number(statement.get("Execution Time")),
        own_costs: false,
    })
}

fn node(plan: &Map<String, Value>) -> PlanNode {
    let node_type = text(plan.get("Node Type")).unwrap_or_default();
    let loops = number(plan.get("Actual Loops"));
    // PostgreSQL reports the time of one run; the tree needs what the step took in all of them.
    let actual_ms = number(plan.get("Actual Total Time")).map(|ms| ms * loops.unwrap_or(1.0));
    let table = text(plan.get("Relation Name"));
    let alias = text(plan.get("Alias")).filter(|alias| Some(alias) != table.as_ref());
    let filter = first_text(plan, &FILTER_KEYS);
    let estimated_rows = number(plan.get("Plan Rows"));
    PlanNode {
        operation: operation(&node_type, plan),
        full_scan: node_type == "Seq Scan",
        spills: spills(plan),
        table,
        alias,
        index: text(plan.get("Index Name")),
        condition: first_text(plan, &CONDITION_KEYS),
        // The planner's rows are already what it expects to pass the filter.
        filtered_rows: estimated_rows.filter(|_| filter.is_some()),
        filter,
        detail: first_text(plan, &DETAIL_KEYS),
        estimated_rows,
        cost: number(plan.get("Total Cost")),
        actual_rows: number(plan.get("Actual Rows")),
        actual_ms,
        loops,
        children: plan
            .get("Plans")
            .and_then(Value::as_array)
            .map(|plans| {
                plans
                    .iter()
                    .filter_map(Value::as_object)
                    .map(node)
                    .collect()
            })
            .unwrap_or_default(),
        ..PlanNode::default()
    }
}

/// The node's name as the text plan prints it: `Hash Left Join`, `Partial HashAggregate`, `Index Scan Backward`.
fn operation(node_type: &str, plan: &Map<String, Value>) -> String {
    let mut name = match text(plan.get("Join Type")).as_deref() {
        Some("Inner") | None => node_type.to_owned(),
        Some(join) => match node_type.strip_suffix(" Join") {
            Some(method) => format!("{method} {join} Join"),
            None => format!("{node_type} ({join})"),
        },
    };
    if node_type == "Aggregate" {
        name = match text(plan.get("Strategy")).as_deref() {
            Some("Hashed") => "HashAggregate".into(),
            Some("Sorted") => "GroupAggregate".into(),
            Some("Mixed") => "MixedAggregate".into(),
            _ => name,
        };
    }
    if let Some(mode) = text(plan.get("Partial Mode")).filter(|mode| mode != "Simple") {
        name = format!("{mode} {name}");
    }
    if text(plan.get("Scan Direction")).as_deref() == Some("Backward") {
        name.push_str(" Backward");
    }
    if plan.get("Parallel Aware").and_then(Value::as_bool) == Some(true) {
        name = format!("Parallel {name}");
    }
    name
}

/// A sort that went to disk, or a hash split into batches because it did not fit in `work_mem`.
fn spills(plan: &Map<String, Value>) -> bool {
    text(plan.get("Sort Space Type")).as_deref() == Some("Disk")
        || number(plan.get("Hash Batches")).is_some_and(|batches| batches > 1.0)
}

/// The first of `keys` the node has, as text; a list (a sort key) is joined with commas.
fn first_text(plan: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| match plan.get(*key)? {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOIN: &str = include_str!("fixtures/postgres-join.json");
    const ANALYZE: &str = include_str!("fixtures/postgres-analyze.json");

    #[test]
    fn a_plan_reads_as_a_tree_of_operations_with_rows_and_costs() {
        let plan = parse(JOIN).unwrap();
        let sort = plan.root.unwrap();
        assert_eq!(sort.operation, "Sort");
        assert_eq!(sort.detail.as_deref(), Some("o.total DESC"));
        assert_eq!(plan.total_cost, Some(855.98));
        assert_eq!(plan.execution_ms, None);

        let join = &sort.children[0];
        assert_eq!(join.operation, "Hash Join");
        assert_eq!(join.condition.as_deref(), Some("(o.customer_id = c.id)"));

        let orders = &join.children[0];
        assert_eq!(orders.operation, "Seq Scan");
        assert_eq!(orders.table.as_deref(), Some("plan_orders"));
        assert_eq!(orders.alias.as_deref(), Some("o"));
        assert_eq!(
            orders.filter.as_deref(),
            Some("(status = 'refunded'::text)")
        );
        assert_eq!(orders.estimated_rows, Some(805.0));
        assert_eq!(orders.cost, Some(755.0));
        assert!(orders.full_scan);
        assert_eq!(orders.actual_rows, None);

        let customers = &join.children[1].children[0];
        assert_eq!(customers.table.as_deref(), Some("plan_customers"));
    }

    #[test]
    fn an_analyzed_plan_adds_real_rows_times_and_loops() {
        let plan = parse(ANALYZE).unwrap();
        assert_eq!(plan.planning_ms, Some(0.739));
        assert_eq!(plan.execution_ms, Some(29.347));
        let sort = plan.root.unwrap();
        assert_eq!(sort.actual_rows, Some(40000.0));
        assert_eq!(sort.actual_ms, Some(28.306));
        assert_eq!(sort.loops, Some(1.0));
    }

    #[test]
    fn a_sort_on_disk_spills_and_a_hash_in_one_batch_does_not() {
        let sort = parse(ANALYZE).unwrap().root.unwrap();
        assert!(sort.spills);
        let hash = &sort.children[0].children[1];
        assert_eq!(hash.operation, "Hash");
        assert!(!hash.spills);
    }

    #[test]
    fn a_step_run_several_times_counts_the_time_of_every_run() {
        let json = r#"[{"Plan": {"Node Type": "Index Scan", "Index Name": "orders_pkey",
            "Relation Name": "orders", "Alias": "orders", "Scan Direction": "Backward",
            "Total Cost": 8.3, "Plan Rows": 1, "Actual Total Time": 0.5, "Actual Rows": 1,
            "Actual Loops": 40, "Index Cond": "(id = c.id)"}}]"#;
        let scan = parse(json).unwrap().root.unwrap();
        assert_eq!(scan.operation, "Index Scan Backward");
        assert_eq!(scan.actual_ms, Some(20.0));
        assert_eq!(scan.index.as_deref(), Some("orders_pkey"));
        assert_eq!(scan.alias, None);
        assert!(!scan.full_scan);
    }

    #[test]
    fn joins_and_aggregates_are_named_as_the_text_plan_names_them() {
        let named = |fields: &str| {
            let json = format!(r#"[{{"Plan": {{{fields}}}}}]"#);
            parse(&json).unwrap().root.unwrap().operation
        };
        assert_eq!(
            named(r#""Node Type": "Hash Join", "Join Type": "Left""#),
            "Hash Left Join"
        );
        assert_eq!(
            named(r#""Node Type": "Nested Loop", "Join Type": "Semi""#),
            "Nested Loop (Semi)"
        );
        assert_eq!(
            named(r#""Node Type": "Aggregate", "Strategy": "Hashed", "Partial Mode": "Partial""#),
            "Partial HashAggregate"
        );
        assert_eq!(
            named(r#""Node Type": "Seq Scan", "Parallel Aware": true"#),
            "Parallel Seq Scan"
        );
    }

    #[test]
    fn text_that_is_not_a_plan_is_not_read() {
        assert_eq!(parse("Seq Scan on orders"), None);
        assert_eq!(parse("[]"), None);
        assert_eq!(parse(r#"[{"Query": 1}]"#), None);
    }
}
