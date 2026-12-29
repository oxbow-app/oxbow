import { ConnectionConfig } from '@connections/ipc/connection-config';

/** Where Import Connections looks (Rust `connections::import::ImportSource`). */
export type ImportSource = 'tablePlus' | 'dbeaver' | 'dataGrip' | 'pgpass' | 'myCnf';

/** Whether an import brings the connection's password along (Rust `PasswordState`). */
export type PasswordState = 'included' | 'none' | 'unreadable';

/** Something said about a source besides its connections (Rust `SourceNote`). */
export type SourceNote =
  | { kind: 'passwordsUnreadable' }
  | { kind: 'unreadable'; file: string }
  | { kind: 'unsupportedEngines'; count: number };

/** What a scan found in one source (Rust `SourceReport`). `present`: its files are on this computer. */
export type SourceReport = {
  source: ImportSource;
  present: boolean;
  notes: SourceNote[];
};

/**
 * A connection a source knows (Rust `FoundConnection`), without its secrets, which stay in the backend. `config`
 * has no id yet; `duplicateOf` names a saved connection to the same database as the same user.
 */
export type FoundConnection = {
  key: string;
  source: ImportSource;
  config: ConnectionConfig;
  password: PasswordState;
  duplicateOf: string | null;
};

/** Every source and the connections they gave (Rust `ScanReport`). */
export type ScanReport = {
  sources: SourceReport[];
  connections: FoundConnection[];
};
