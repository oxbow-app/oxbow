//! The plans of the wire fixture, built here because a step's working fields are private to this module.

use super::model::{
    AnalyzeSupport, IndexSuggestion, PlanFlag, PlanNode, QueryPlan, SuggestionReason,
};

/// A plan that ran, with every flag and both kinds of suggestion; one the engine's output gave no tree for;
/// and one from an engine that reports only its steps.
pub fn fixture_samples() -> Vec<QueryPlan> {
    let scan = PlanNode {
        id: 1,
        operation: "Seq Scan".into(),
        table: Some("orders".into()),
        alias: Some("o".into()),
        filter: Some("(status = 'refunded'::text)".into()),
        estimated_rows: Some(8.0),
        cost: Some(755.0),
        actual_rows: Some(800.0),
        actual_ms: Some(4.25),
        loops: Some(1.0),
        share: Some(0.75),
        flags: vec![
            PlanFlag::MostExpensive,
            PlanFlag::Misestimate {
                factor: 100.0,
                underestimated: true,
            },
            PlanFlag::FullScan {
                table_rows: 40000.0,
            },
        ],
        ..PlanNode::default()
    };
    let sort = PlanNode {
        id: 0,
        operation: "Sort".into(),
        index: Some("orders_pkey".into()),
        condition: Some("(id = 1)".into()),
        detail: Some("o.total DESC".into()),
        estimated_rows: Some(8.0),
        cost: Some(760.5),
        actual_rows: Some(800.0),
        actual_ms: Some(5.5),
        loops: Some(1.0),
        share: Some(0.25),
        flags: vec![PlanFlag::SpillsToDisk],
        children: vec![scan],
        ..PlanNode::default()
    };
    vec![
        QueryPlan {
            analyzed: true,
            analyze: AnalyzeSupport::Available,
            root: Some(sort),
            raw: "[{\"Plan\": {}}]".into(),
            planning_ms: Some(0.5),
            execution_ms: Some(5.75),
            total_cost: Some(760.5),
            suggestions: vec![
                suggestion("status", SuggestionReason::Filter),
                suggestion("customer_id", SuggestionReason::Join),
            ],
        },
        QueryPlan {
            analyzed: false,
            analyze: AnalyzeSupport::NotARead,
            root: None,
            raw: "QUERY PLAN\n".into(),
            planning_ms: None,
            execution_ms: None,
            total_cost: None,
            suggestions: Vec::new(),
        },
        QueryPlan {
            analyzed: false,
            analyze: AnalyzeSupport::Unsupported,
            root: Some(PlanNode {
                operation: "Scan".into(),
                table: Some("orders".into()),
                ..PlanNode::default()
            }),
            raw: "QUERY PLAN\n`--SCAN orders\n".into(),
            planning_ms: None,
            execution_ms: None,
            total_cost: None,
            suggestions: Vec::new(),
        },
    ]
}

fn suggestion(column: &str, reason: SuggestionReason) -> IndexSuggestion {
    IndexSuggestion {
        node_id: 1,
        table: "orders".into(),
        columns: vec![column.to_owned()],
        reason,
        statement: format!(
            "CREATE INDEX \"orders_{column}_idx\" ON \"public\".\"orders\" (\"{column}\")"
        ),
    }
}
