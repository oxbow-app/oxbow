/** Why a read-only connection refused a statement (Rust `sql::ReadOnlyRefusal`). */
export type ReadOnlyRefusal =
  'changesData' | 'changesSchema' | 'turnsOffReadOnly' | 'executableComment' | 'changesServer';
