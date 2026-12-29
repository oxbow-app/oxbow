/**
 * One session connected to the server (Rust `admin::ServerProcess`). Fields the login may not see are null.
 */
export type ServerProcess = {
  /** PostgreSQL's backend pid or MySQL's connection id, which Cancel Query and Kill Session take. */
  id: number;
  user: string | null;
  database: string | null;
  /** Where it connects from (`10.0.0.4:51234`, `localhost`). */
  client: string | null;
  /** The name the client gave itself (PostgreSQL only). */
  application: string | null;
  /** `active`, `idle`, `idle in transaction` (PostgreSQL) or the command (`Query`, `Sleep`) in MySQL. */
  state: string | null;
  /** How long it has been in that state, or running its query. */
  seconds: number | null;
  /** The statement running, or the last one when idle. */
  query: string | null;
};

/** The server's sessions, except the one reading them (Rust `admin::ProcessList`). */
export type ProcessList = {
  processes: ServerProcess[];
  /** Whether the login sees every session in full; without the privilege, others are hidden or blank. */
  seesAll: boolean;
};
