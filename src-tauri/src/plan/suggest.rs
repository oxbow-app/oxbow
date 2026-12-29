//! Index suggestions, only where one is safe to make: a step reads every row of a large table to apply a
//! plain filter or join on columns no index starts with. Anything less clear gets no suggestion.

use std::collections::HashMap;

use crate::ddl::{SchemaChange, build_schema_changes};
use crate::domain::{EngineKind, TableIndex};

use super::condition::{ComparedColumn, Target, compared_columns};
use super::model::{IndexSuggestion, PlanFlag, PlanNode, SuggestionReason};

/// A filter that keeps more of the table than this is served better by the scan it already gets.
const MAX_KEPT_SHARE: f64 = 0.2;
/// More suggestions than this stop being read.
const MAX_SUGGESTIONS: usize = 3;

/// What is known about the table a step scans.
#[derive(Debug, Clone, PartialEq)]
pub struct TableFacts {
    pub schema: String,
    pub table: String,
    /// The engine's estimate of its rows.
    pub rows: f64,
    pub columns: Vec<String>,
    pub indexes: Vec<TableIndex>,
}

/// The indexes worth suggesting for the steps flagged as full scans of large tables. `facts` holds each
/// such step's table by the step's id.
pub fn suggest(
    engine: EngineKind,
    root: &PlanNode,
    analyzed: bool,
    facts: &HashMap<u32, TableFacts>,
) -> Vec<IndexSuggestion> {
    let mut suggestions: Vec<IndexSuggestion> = Vec::new();
    visit(root, &mut Vec::new(), &mut |node, above| {
        let Some(table) = facts.get(&node.id) else {
            return;
        };
        let is_large_scan = node
            .flags
            .iter()
            .any(|flag| matches!(flag, PlanFlag::FullScan { .. }));
        if !is_large_scan || suggestions.len() >= MAX_SUGGESTIONS {
            return;
        }
        let Some(suggestion) = suggestion(engine, node, above, analyzed, table) else {
            return;
        };
        let repeated = suggestions
            .iter()
            .any(|other| other.table == suggestion.table && other.columns == suggestion.columns);
        if !repeated {
            suggestions.push(suggestion);
        }
    });
    suggestions
}

/// Visits every step with the steps above it, nearest last.
fn visit<'a>(
    node: &'a PlanNode,
    above: &mut Vec<&'a PlanNode>,
    each: &mut dyn FnMut(&'a PlanNode, &[&'a PlanNode]),
) {
    each(node, above);
    above.push(node);
    for child in &node.children {
        visit(child, above, each);
    }
    above.pop();
}

fn suggestion(
    engine: EngineKind,
    scan: &PlanNode,
    above: &[&PlanNode],
    analyzed: bool,
    table: &TableFacts,
) -> Option<IndexSuggestion> {
    let alias = scan.alias.as_deref().unwrap_or(&table.table);
    let names = [table.table.as_str(), alias];
    let target = |qualified_only| Target {
        names: &names,
        columns: &table.columns,
        qualified_only,
    };
    // MySQL's tree puts a scan's filter in a step of its own right above it.
    let filter_step = above
        .last()
        .copied()
        .filter(|parent| parent.table.is_none() && parent.children.len() == 1);
    let mut compared: Vec<ComparedColumn> = Vec::new();
    let mut add = |condition: &Option<String>, qualified_only: bool| {
        let Some(condition) = condition else {
            return;
        };
        for column in compared_columns(condition, target(qualified_only)) {
            if !compared.iter().any(|other| other.name == column.name) {
                compared.push(column);
            }
        }
    };
    add(&scan.filter, false);
    add(&scan.condition, false);
    if let Some(step) = filter_step {
        add(&step.filter, false);
    }
    // A join's condition sits on the join, one or two steps up (PostgreSQL hashes the scan in between).
    for step in above.iter().rev().take(2) {
        add(&step.condition, true);
        add(&step.filter, true);
    }

    // An index for the filter narrows the scan by itself; the join's columns only matter without one.
    let filters: Vec<ComparedColumn> = compared
        .iter()
        .filter(|column| !column.join)
        .cloned()
        .collect();
    let (compared, reason) = if filters.is_empty() {
        (compared, SuggestionReason::Join)
    } else {
        (filters, SuggestionReason::Filter)
    };
    let columns = index_columns(&compared);
    let first = columns.first()?;
    if reason == SuggestionReason::Filter && keeps_too_much(scan, filter_step, analyzed, table) {
        return None;
    }
    let leads_an_index = |column: &String| {
        table.indexes.iter().any(|index| {
            index.predicate.is_none()
                && index
                    .columns
                    .first()
                    .is_some_and(|leading| leading.eq_ignore_ascii_case(column))
        })
    };
    let equalities: Vec<&String> = compared
        .iter()
        .filter(|column| column.equality)
        .map(|column| &column.name)
        .collect();
    // The planner would have used an index that starts with any of the compared columns; one more would
    // not change its mind.
    if equalities.iter().any(|column| leads_an_index(column)) || leads_an_index(first) {
        return None;
    }
    let change = SchemaChange::CreateIndex {
        table: table.table.clone(),
        name: None,
        columns: columns.clone(),
        unique: false,
    };
    let statement = build_schema_changes(engine, &table.schema, &[change])
        .ok()?
        .into_iter()
        .next()?
        .sql;
    Some(IndexSuggestion {
        node_id: scan.id,
        table: table.table.clone(),
        columns,
        reason,
        statement,
    })
}

/// The columns compared for equality, then one range column: an index can only use the first range.
fn index_columns(compared: &[ComparedColumn]) -> Vec<String> {
    let equalities = compared.iter().filter(|column| column.equality);
    let range = compared.iter().find(|column| !column.equality);
    equalities
        .chain(range)
        .map(|column| column.name.clone())
        .collect()
}

/// Whether the filter is known to keep a large part of the table, which an index would not speed up.
/// Not knowing counts as not keeping too much.
fn keeps_too_much(
    scan: &PlanNode,
    filter_step: Option<&PlanNode>,
    analyzed: bool,
    table: &TableFacts,
) -> bool {
    let filtered = filter_step
        .filter(|step| step.filter.is_some())
        .unwrap_or(scan);
    let kept = if analyzed {
        filtered.actual_rows
    } else {
        filtered.filtered_rows
    };
    kept.is_some_and(|rows| table.rows > 0.0 && rows / table.rows > MAX_KEPT_SHARE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::highlight::{for_each, highlight};
    use crate::plan::{mysql_json, mysql_tree, postgres};

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;

    fn index(name: &str, columns: &[&str]) -> TableIndex {
        TableIndex {
            name: name.into(),
            columns: columns.iter().map(|column| (*column).to_owned()).collect(),
            unique: false,
            primary: false,
            method: "btree".into(),
            predicate: None,
        }
    }

    fn orders(schema: &str, indexes: Vec<TableIndex>) -> TableFacts {
        TableFacts {
            schema: schema.into(),
            table: "plan_orders".into(),
            rows: 40_000.0,
            columns: ["id", "customer_id", "status", "total"]
                .map(String::from)
                .to_vec(),
            indexes,
        }
    }

    /// The plan with every scan of `o` flagged as a large full scan, and the facts of its table.
    fn prepared(
        mut root: PlanNode,
        analyzed: bool,
        own_costs: bool,
        table: &TableFacts,
    ) -> (PlanNode, HashMap<u32, TableFacts>) {
        highlight(&mut root, analyzed, own_costs);
        let mut facts = HashMap::new();
        for_each(&mut root, &mut |node| {
            let scans_orders = node.full_scan
                && [node.alias.as_deref(), node.table.as_deref()]
                    .iter()
                    .any(|name| matches!(name, Some("o" | "plan_orders")));
            if scans_orders {
                node.alias = Some("o".into());
                node.flags.push(PlanFlag::FullScan {
                    table_rows: table.rows,
                });
                facts.insert(node.id, table.clone());
            }
        });
        (root, facts)
    }

    fn postgres_join(indexes: Vec<TableIndex>) -> Vec<IndexSuggestion> {
        let parsed = postgres::parse(include_str!("fixtures/postgres-join.json")).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            false,
            false,
            &orders("public", indexes),
        );
        suggest(PG, &root, false, &facts)
    }

    #[test]
    fn a_filter_on_a_column_without_an_index_gets_one_suggested() {
        let suggestions = postgres_join(vec![index("plan_orders_pkey", &["id"])]);
        let [suggestion] = suggestions.as_slice() else {
            panic!("one suggestion: {suggestions:?}");
        };
        // The filter on `status`; the join on `customer_id`, on the Hash Join above, is left out of it.
        assert_eq!(suggestion.columns, ["status"]);
        assert_eq!(suggestion.reason, SuggestionReason::Filter);
        assert_eq!(suggestion.table, "plan_orders");
        assert_eq!(suggestion.node_id, 2);
        assert_eq!(
            suggestion.statement,
            "CREATE INDEX \"plan_orders_status_idx\" ON \"public\".\"plan_orders\" (\"status\")"
        );
    }

    #[test]
    fn a_column_that_already_leads_an_index_gets_none() {
        assert!(postgres_join(vec![index("plan_orders_status", &["status", "total"])]).is_empty());
    }

    #[test]
    fn an_index_the_column_only_follows_in_does_not_count() {
        let suggestions = postgres_join(vec![index("by_total", &["total", "status"])]);
        assert_eq!(suggestions.len(), 1);
    }

    #[test]
    fn a_partial_index_does_not_count() {
        let mut partial = index("paid_only", &["status"]);
        partial.predicate = Some("(total > 0)".into());
        assert_eq!(postgres_join(vec![partial]).len(), 1);
    }

    #[test]
    fn a_scan_that_is_not_flagged_as_large_gets_none() {
        let parsed = postgres::parse(include_str!("fixtures/postgres-join.json")).unwrap();
        let mut root = parsed.root.unwrap();
        highlight(&mut root, false, false);
        let facts = HashMap::from([(2, orders("public", Vec::new()))]);
        assert!(suggest(PG, &root, false, &facts).is_empty());
    }

    #[test]
    fn a_filter_that_keeps_most_of_the_table_gets_none() {
        let json = r#"[{"Plan": {"Node Type": "Seq Scan", "Relation Name": "plan_orders",
            "Alias": "o", "Total Cost": 755.0, "Plan Rows": 39200,
            "Filter": "(status = 'paid'::text)"}}]"#;
        let parsed = postgres::parse(json).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            false,
            false,
            &orders("public", Vec::new()),
        );
        assert!(suggest(PG, &root, false, &facts).is_empty());
    }

    #[test]
    fn a_join_alone_is_suggested_as_a_join() {
        let parsed = postgres::parse(include_str!("fixtures/postgres-analyze.json")).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            true,
            false,
            &orders("public", Vec::new()),
        );
        let suggestions = suggest(PG, &root, true, &facts);
        let [suggestion] = suggestions.as_slice() else {
            panic!("one suggestion: {suggestions:?}");
        };
        assert_eq!(suggestion.columns, ["customer_id"]);
        assert_eq!(suggestion.reason, SuggestionReason::Join);
    }

    #[test]
    fn mysqls_json_plan_gets_the_same_suggestion_in_its_own_ddl() {
        let parsed = mysql_json::parse(include_str!("fixtures/mysql-join.json")).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            false,
            true,
            &orders("oxbow", Vec::new()),
        );
        let suggestions = suggest(MY, &root, false, &facts);
        let [suggestion] = suggestions.as_slice() else {
            panic!("one suggestion: {suggestions:?}");
        };
        assert_eq!(suggestion.columns, ["status"]);
        assert_eq!(
            suggestion.statement,
            "ALTER TABLE `oxbow`.`plan_orders` ADD INDEX `plan_orders_status_idx` (`status`)"
        );
    }

    #[test]
    fn mysqls_tree_reads_the_filter_from_the_step_above_the_scan() {
        let parsed = mysql_tree::parse(include_str!("fixtures/mysql-analyze.txt")).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            true,
            false,
            &orders("oxbow", Vec::new()),
        );
        let suggestions = suggest(MY, &root, true, &facts);
        let [suggestion] = suggestions.as_slice() else {
            panic!("one suggestion: {suggestions:?}");
        };
        // 800 of 40,000 rows pass the filter.
        assert_eq!(suggestion.columns, ["status"]);
        assert_eq!(suggestion.reason, SuggestionReason::Filter);
    }

    #[test]
    fn a_condition_with_an_or_gets_none() {
        let json = r#"[{"Plan": {"Node Type": "Seq Scan", "Relation Name": "plan_orders",
            "Alias": "o", "Total Cost": 755.0, "Plan Rows": 900,
            "Filter": "((status = 'refunded'::text) OR (total > '400'::numeric))"}}]"#;
        let parsed = postgres::parse(json).unwrap();
        let (root, facts) = prepared(
            parsed.root.unwrap(),
            false,
            false,
            &orders("public", Vec::new()),
        );
        assert!(suggest(PG, &root, false, &facts).is_empty());
    }
}
