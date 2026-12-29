const FINE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 });
const COARSE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 });
const SECONDS = new Intl.NumberFormat('en-US', {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

/**
 * A step's time: "0.37 ms" under ten milliseconds, where the hundredths tell steps apart, "28.3 ms" under a
 * second, "1.24 s" from there.
 */
export function formatPlanTime(milliseconds: number): string {
  if (milliseconds < 10) {
    return `${FINE.format(milliseconds)} ms`;
  }
  if (milliseconds < 1000) {
    return `${COARSE.format(milliseconds)} ms`;
  }
  return `${SECONDS.format(milliseconds / 1000)} s`;
}
