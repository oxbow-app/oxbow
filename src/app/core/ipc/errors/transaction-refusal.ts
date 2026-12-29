/** Why the session's open transaction stopped a statement or a task; nothing was sent (Rust `TransactionRefusal`). */
export type TransactionRefusal = 'implicitCommit' | 'transactionOpen' | 'transactionFailed';
