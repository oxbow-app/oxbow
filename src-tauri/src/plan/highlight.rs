//! What a plan's own numbers say is expensive: each step's share of the statement, the step with the
//! largest one, row estimates that were far off, and sorts or hashes that went to disk. Full scans of large
//! tables need the tables' sizes, which the service adds.

use super::model::{PlanFlag, PlanNode};

/// How far off the planner's rows must be to be worth pointing at.
const MISESTIMATE_FACTOR: f64 = 10.0;

/// Numbers every step, gives each its share of the statement and flags what its own numbers show.
/// `own_costs`: a step's cost does not include its inputs' (see `ParsedPlan::own_costs`).
pub fn highlight(root: &mut PlanNode, analyzed: bool, own_costs: bool) {
    number_steps(root, &mut 0);
    let timed = analyzed && any(root, &|node| node.actual_ms.is_some());
    let own: Vec<f64> = if timed {
        let mut own = Vec::new();
        own_parts(root, &|node| node.actual_ms, &mut own);
        own
    } else if own_costs {
        own_costs_of(root)
    } else {
        let mut own = Vec::new();
        own_parts(root, &|node| node.cost, &mut own);
        own
    };
    let total: f64 = own.iter().sum();
    let most_expensive = most_expensive(&own);
    for_each(root, &mut |node| {
        let part = own.get(node.id as usize).copied().unwrap_or(0.0);
        node.share = (total > 0.0).then_some(part / total);
        if most_expensive == Some(node.id) {
            node.flags.push(PlanFlag::MostExpensive);
        }
        if let Some(flag) = misestimate(node).filter(|_| analyzed) {
            node.flags.push(flag);
        }
        if node.spills {
            node.flags.push(PlanFlag::SpillsToDisk);
        }
    });
}

/// Ids in the order the tree is drawn: a step, then its inputs.
fn number_steps(node: &mut PlanNode, next: &mut u32) {
    node.id = *next;
    *next += 1;
    for child in &mut node.children {
        number_steps(child, next);
    }
}

/// Each step's own part of a measure that includes its inputs (PostgreSQL's costs and times), by id: its
/// value less its inputs'. Returns the value the step stands for upwards: its own, or its inputs' sum when
/// it reports none.
fn own_parts(
    node: &PlanNode,
    measure: &dyn Fn(&PlanNode) -> Option<f64>,
    own: &mut Vec<f64>,
) -> f64 {
    let position = own.len();
    own.push(0.0);
    let inputs: f64 = node
        .children
        .iter()
        .map(|child| own_parts(child, measure, own))
        .sum();
    let Some(value) = measure(node) else {
        return inputs;
    };
    own[position] = (value - inputs).max(0.0);
    value.max(inputs)
}

/// Each step's cost when steps report their own: the root's is the statement's, so its own part is what
/// its steps do not account for.
fn own_costs_of(root: &PlanNode) -> Vec<f64> {
    let mut own = Vec::new();
    collect(root, &mut |node| own.push(node.cost.unwrap_or(0.0)));
    let below: f64 = own.iter().skip(1).sum();
    if let Some(first) = own.first_mut() {
        *first = (*first - below).max(0.0);
    }
    own
}

/// The id of the step with the largest part, when there are several steps and one of them stands out.
fn most_expensive(own: &[f64]) -> Option<u32> {
    if own.len() < 2 {
        return None;
    }
    let (position, largest) = own.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if *largest <= 0.0 {
        return None;
    }
    u32::try_from(position).ok()
}

fn misestimate(node: &PlanNode) -> Option<PlanFlag> {
    // A step that never ran says nothing about the estimate.
    if node.loops == Some(0.0) {
        return None;
    }
    let estimated = node.estimated_rows?.max(1.0);
    let actual = node.actual_rows?.max(1.0);
    let factor = (actual / estimated).max(estimated / actual);
    if factor < MISESTIMATE_FACTOR {
        return None;
    }
    Some(PlanFlag::Misestimate {
        factor: factor.round(),
        underestimated: actual > estimated,
    })
}

fn any(node: &PlanNode, test: &dyn Fn(&PlanNode) -> bool) -> bool {
    test(node) || node.children.iter().any(|child| any(child, test))
}

fn collect(node: &PlanNode, visit: &mut dyn FnMut(&PlanNode)) {
    visit(node);
    for child in &node.children {
        collect(child, visit);
    }
}

/// Visits every step, a step before its inputs.
pub(super) fn for_each(node: &mut PlanNode, visit: &mut dyn FnMut(&mut PlanNode)) {
    visit(node);
    for child in &mut node.children {
        for_each(child, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{mysql_json, mysql_tree, postgres};

    fn flat(node: &PlanNode) -> Vec<&PlanNode> {
        let mut nodes = vec![node];
        for child in &node.children {
            nodes.extend(flat(child));
        }
        nodes
    }

    fn flagged<'a>(root: &'a PlanNode, wanted: &PlanFlag) -> Vec<&'a str> {
        flat(root)
            .into_iter()
            .filter(|node| node.flags.contains(wanted))
            .map(|node| node.operation.as_str())
            .collect()
    }

    fn total_share(root: &PlanNode) -> f64 {
        flat(root).iter().filter_map(|node| node.share).sum()
    }

    #[test]
    fn an_estimated_plan_shares_out_the_cost_and_flags_the_costliest_step() {
        let parsed = postgres::parse(include_str!("fixtures/postgres-join.json")).unwrap();
        let mut root = parsed.root.unwrap();
        highlight(&mut root, false, parsed.own_costs);

        let ids: Vec<u32> = flat(&root).iter().map(|node| node.id).collect();
        assert_eq!(ids, [0, 1, 2, 3, 4]);
        assert!((total_share(&root) - 1.0).abs() < 1e-9);
        // 755 of 855.98 is the scan of plan_orders; the sort on top adds 40.87.
        let scan = &root.children[0].children[0];
        assert!((scan.share.unwrap() - 755.0 / 855.98).abs() < 1e-9);
        assert!((root.share.unwrap() - (855.98 - 815.11) / 855.98).abs() < 1e-9);
        assert_eq!(flagged(&root, &PlanFlag::MostExpensive), ["Seq Scan"]);
        assert!(flagged(&root, &PlanFlag::SpillsToDisk).is_empty());
    }

    #[test]
    fn an_analyzed_plan_shares_out_the_time_and_flags_the_sort_on_disk() {
        let parsed = postgres::parse(include_str!("fixtures/postgres-analyze.json")).unwrap();
        let mut root = parsed.root.unwrap();
        highlight(&mut root, true, parsed.own_costs);

        // The sort took 28.306 ms with its inputs, which took 7.249.
        assert!((root.share.unwrap() - (28.306 - 7.249) / 28.306).abs() < 1e-9);
        assert_eq!(flagged(&root, &PlanFlag::MostExpensive), ["Sort"]);
        assert_eq!(flagged(&root, &PlanFlag::SpillsToDisk), ["Sort"]);
        assert!((total_share(&root) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn mysql_costs_are_each_steps_own() {
        let parsed = mysql_json::parse(include_str!("fixtures/mysql-join.json")).unwrap();
        let mut root = parsed.root.unwrap();
        highlight(&mut root, false, parsed.own_costs);

        assert!((total_share(&root) - 1.0).abs() < 1e-9);
        let orders = &root.children[0].children[0].children[0];
        // The sort and the two tables add up to the statement's 9282.56 (a cent over, from rounding), so
        // the block itself has nothing of its own.
        let steps = 3932.90 + (3579.86 + 393.29) + (983.23 + 393.29);
        assert!((orders.share.unwrap() - (3579.86 + 393.29) / steps).abs() < 1e-9);
        assert_eq!(root.share, Some(0.0));
        assert_eq!(
            flagged(&root, &PlanFlag::MostExpensive),
            ["Full Table Scan"]
        );
    }

    #[test]
    fn rows_off_by_ten_times_or_more_are_flagged_only_when_the_statement_ran() {
        let parsed = mysql_tree::parse(include_str!("fixtures/mysql-analyze.txt")).unwrap();
        let mut root = parsed.root.clone().unwrap();
        highlight(&mut root, true, parsed.own_costs);
        // 39,329 rows expected from the join, the sort and the filter; 800 came.
        let off = PlanFlag::Misestimate {
            factor: 49.0,
            underestimated: false,
        };
        assert_eq!(
            flagged(&root, &off),
            ["Nested loop inner join", "Sort", "Filter"]
        );

        let mut estimated = parsed.root.unwrap();
        highlight(&mut estimated, false, parsed.own_costs);
        assert!(flat(&estimated).iter().all(|node| {
            !node
                .flags
                .iter()
                .any(|flag| matches!(flag, PlanFlag::Misestimate { .. }))
        }));
    }

    #[test]
    fn more_rows_than_expected_is_an_underestimate() {
        let mut node = PlanNode {
            estimated_rows: Some(1.0),
            actual_rows: Some(2500.0),
            ..PlanNode::default()
        };
        highlight(&mut node, true, false);
        assert_eq!(
            node.flags,
            [PlanFlag::Misestimate {
                factor: 2500.0,
                underestimated: true
            }]
        );
    }

    #[test]
    fn a_plan_without_costs_or_times_has_no_shares() {
        let mut root = PlanNode {
            operation: "Query".into(),
            children: vec![PlanNode::default(), PlanNode::default()],
            ..PlanNode::default()
        };
        highlight(&mut root, false, false);
        assert!(flat(&root).iter().all(|node| node.share.is_none()));
        assert!(flat(&root).iter().all(|node| node.flags.is_empty()));
    }
}
