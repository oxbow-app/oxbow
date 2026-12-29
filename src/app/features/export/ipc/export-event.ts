/** One message on a file export's channel (Rust `commands::ExportEvent`): rows written so far by a re-run. */
export type ExportEvent = { kind: 'progress'; rowsWritten: number };
