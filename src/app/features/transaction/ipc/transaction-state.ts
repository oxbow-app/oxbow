/**
 * The commit mode of a window's session and the transaction open on it (Rust `sessions::TransactionState`). Every
 * tab of the window shares the session, so this is the window's, not a tab's.
 */
export type TransactionState = {
  /** Statements wait in a transaction for Commit or Roll Back instead of committing one by one. */
  manualCommit: boolean;
  /** A transaction is open: the one manual commit opened, or a `BEGIN` the user ran. */
  open: boolean;
  /** A statement failed inside it and the engine aborted it (PostgreSQL): only Roll Back ends it. */
  failed: boolean;
  /** Statements and saved grid edits that ran inside the open transaction. */
  statements: number;
  /** The engine commits the open transaction by itself before a schema change (MySQL, MariaDB). */
  schemaChangesCommit: boolean;
};

/** A `session-transaction` event: the new state of session `sessionId`'s transaction. */
export type TransactionEvent = TransactionState & { sessionId: string };
