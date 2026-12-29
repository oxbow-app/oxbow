const WHOLE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });

/** Rows and loops, which planners report as numbers with decimals: "39,329". */
export function formatPlanCount(count: number): string {
  return WHOLE.format(count);
}
