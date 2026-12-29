import { GrantScope } from './grant-scope';
import { UserRef } from './server-user';

/** A database to create or drop (Rust `admin::DatabaseChange`). */
export type DatabaseChange =
  | { kind: 'create'; name: string; owner: string | null; encoding: string | null }
  | { kind: 'drop'; name: string };

/** A change to a user or its privileges (Rust `admin::UserChange`). */
export type UserChange =
  /** With `readOnly` the user can read the tables and views of the schemas the connection's login sees. */
  | { kind: 'create'; user: UserRef; password: string; readOnly: boolean }
  | { kind: 'setPassword'; user: UserRef; password: string }
  | { kind: 'grant'; user: UserRef; scope: GrantScope; privileges: string[] }
  | { kind: 'revoke'; user: UserRef; scope: GrantScope; privileges: string[] };
