//! What a parser hands over: the tree as the engine reports it, before shares and flags are worked out.

use serde_json::Value;

use super::model::PlanNode;

/// A plan read from one engine's output.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedPlan {
    pub root: Option<PlanNode>,
    pub planning_ms: Option<f64>,
    pub execution_ms: Option<f64>,
    pub total_cost: Option<f64>,
    /// Each node's cost is its own (MySQL's and MariaDB's JSON) instead of including its inputs', except
    /// the root's, which is the statement's.
    pub own_costs: bool,
}

/// A JSON number, or a number written as a string (MySQL quotes its costs).
pub(super) fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|number: &f64| number.is_finite())
}

pub(super) fn text(value: Option<&Value>) -> Option<String> {
    value?.as_str().map(str::to_owned)
}
