const MILLISECONDS = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
const SECONDS = new Intl.NumberFormat('en-US', {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

/** A statement's run time as the status bar shows it: "84 ms" under a second, "1.24 s" from there. */
export function formatElapsed(milliseconds: number): string {
  if (milliseconds < 1000) {
    return `${MILLISECONDS.format(milliseconds)} ms`;
  }
  return `${SECONDS.format(milliseconds / 1000)} s`;
}
