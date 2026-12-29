import { ScopeKind } from '@server-admin/ipc/grant-scope';

/** A password typed twice, so a typo does not lock the user out. */
export type PasswordDraft = {
  password: string;
  confirmation: string;
};

/** The New User sheet's fields. `host` only counts where users are `user@host` accounts. */
export type NewUserDraft = {
  name: string;
  host: string;
  readOnly: boolean;
  credentials: PasswordDraft;
};

/** The Grant sheet's fields; only those the chosen scope uses count. */
export type GrantDraft = {
  scope: ScopeKind;
  database: string;
  schema: string;
  table: string;
  /** Whose new tables get the default privileges (PostgreSQL). */
  owner: string;
  privileges: string[];
};
