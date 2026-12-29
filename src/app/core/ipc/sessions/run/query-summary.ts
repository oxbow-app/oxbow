/** What a finished statement reports (Rust `domain::QuerySummary`). */
export type QuerySummary = {
  rowsReturned: number;
  /** Set for statements that change data. */
  rowsAffected: number | null;
  elapsedMs: number;
  /**
   * The session time zone the zoned values of this result were rendered in (`America/Argentina/Buenos_Aires`,
   * `UTC`, `+05:30`), or a note when the server's zone was not understood. Null for sessions without one.
   */
  timeZone: string | null;
  /** The backend stopped the statement before its last row (the buffer cap, or the end of a browse page). */
  stoppedEarly: boolean;
  /** What the server said besides the result, in arrival order (at most 100). */
  messages: ServerMessage[];
};

/**
 * A notice or warning the server raised while a statement ran (Rust `domain::ServerMessage`): PostgreSQL's
 * `NOTICE`, `WARNING`, `INFO`, `DEBUG`, `LOG`; MySQL's `Warning`, `Note`, `Error` from `SHOW WARNINGS`.
 */
export type ServerMessage = {
  /** As the server names it; compare case-insensitively. */
  severity: string;
  message: string;
  detail: string | null;
  hint: string | null;
  /** SQLSTATE (PostgreSQL) or the numeric error code (MySQL). */
  code: string | null;
};
