/** One message on an import's channel (Rust `commands::ImportEvent`): rows inserted so far, not committed yet. */
export type ImportEvent = { kind: 'progress'; rowsImported: number };
