/** Where a set of privileges applies (Rust `admin::GrantScope`). */
export type GrantScope =
  /** The whole server (MySQL `*.*`). */
  | { kind: 'global' }
  | { kind: 'database'; database: string }
  /** A schema of the current database (PostgreSQL). */
  | { kind: 'schema'; schema: string }
  /** A table or view; in MySQL `schema` is its database. */
  | { kind: 'table'; schema: string; table: string }
  /** Every table a schema has now (PostgreSQL); only for granting and revoking. */
  | { kind: 'allTables'; schema: string }
  /** The privileges tables `owner` creates later get, in `schema` or, when null, everywhere (PostgreSQL). */
  | { kind: 'defaultTables'; schema: string | null; owner: string };

export type ScopeKind = GrantScope['kind'];

/** The privileges a user holds on one scope (Rust `admin::UserGrant`). */
export type UserGrant = {
  scope: GrantScope;
  privileges: string[];
};
