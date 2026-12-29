import { ScopeKind } from './grant-scope';

/** The privileges the engine offers on one kind of scope (Rust `admin::ScopePrivileges`). */
export type ScopePrivileges = {
  scope: ScopeKind;
  privileges: string[];
};

/** What the administration forms offer on the session's engine (Rust `admin::AdminOptions`). */
export type AdminOptions = {
  /** Encodings (PostgreSQL) or character sets (MySQL) for a new database; the first is the usual one. */
  encodings: string[];
  databaseOwner: boolean;
  /** Whether users are `user@host` accounts. */
  userHosts: boolean;
  scopes: ScopePrivileges[];
};
