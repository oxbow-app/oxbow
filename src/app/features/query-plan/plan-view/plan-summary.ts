import { formatPlanCost } from '@query-plan/format/format-plan-cost';
import { formatPlanTime } from '@query-plan/format/format-plan-time';
import { QueryPlan } from '@query-plan/ipc/query-plan';

/** The line above a plan: whether it ran, and the totals the engine reports. */
export type PlanSummary = {
  /** "Estimated Plan" or "Actual Plan". */
  title: string;
  /** "Ran in 28.3 ms", "Planning 0.74 ms", "Cost 855.98", in the order to show them. */
  facts: readonly string[];
};

export function planSummary(plan: QueryPlan): PlanSummary {
  const facts: string[] = [];
  if (plan.executionMs !== null) {
    facts.push(`Ran in ${formatPlanTime(plan.executionMs)}`);
  }
  if (plan.planningMs !== null) {
    facts.push(`Planning ${formatPlanTime(plan.planningMs)}`);
  }
  if (plan.totalCost !== null) {
    facts.push(`Cost ${formatPlanCost(plan.totalCost)}`);
  }
  if (!plan.analyzed) {
    facts.push('Nothing was run');
  }
  return { title: plan.analyzed ? 'Actual Plan' : 'Estimated Plan', facts };
}
