/** One statement of the query history (Rust `domain::HistoryEntry`). */
export type HistoryEntry = {
  sql: string;
  /** The saved connection it ran on. */
  connectionId: string;
  /** When it started: milliseconds since the Unix epoch. */
  executedAtMs: number;
  durationMs: number;
  /** Rows returned, or rows affected by a statement that changes data; null when it failed. */
  rows: number | null;
  /** The error message of a failed statement; null when it succeeded. */
  error: string | null;
};
