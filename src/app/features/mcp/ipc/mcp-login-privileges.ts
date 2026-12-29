/**
 * What the login agents use on a connection may do (Rust `domain::LoginPrivileges`). `null` in a field: Oxbow cannot
 * tell, such as MySQL privileges that come through roles.
 */
export type McpLoginPrivileges = {
  /** The name the server knows the login by, without MySQL's host. */
  readonly user: string;
  readonly writesRows: boolean | null;
  /** Whether it can drop or alter tables that already exist. */
  readonly changesTables: boolean | null;
};
