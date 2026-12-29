const COST = new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 });

/** A cost in the engine's own units: "855.98". */
export function formatPlanCost(cost: number): string {
  return COST.format(cost);
}
