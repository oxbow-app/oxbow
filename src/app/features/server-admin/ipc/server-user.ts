/** A user (PostgreSQL: a role) as the server names it (Rust `admin::UserRef`). MySQL users have a host. */
export type UserRef = {
  name: string;
  host: string | null;
};

/** One user of the server (Rust `admin::ServerUser`). */
export type ServerUser = UserRef & {
  /** Whether it can log in; PostgreSQL roles without it are groups. Null where every user can. */
  canLogin: boolean | null;
  /** What it may do everywhere: `Superuser`, `Create Databases`, `Create Roles`. */
  attributes: string[];
  /** The roles it belongs to (PostgreSQL). */
  memberOf: string[];
};
