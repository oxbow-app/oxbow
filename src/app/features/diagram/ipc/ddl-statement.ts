/**
 * One statement of a batch of schema changes (Rust `ddl::DdlStatement`): it comes from changes `change` to
 * `lastChange` (indexes), the same one unless MySQL joins a table's changes into one `ALTER TABLE`. A change can
 * have no statement (an alter that changes nothing).
 */
export type DdlStatement = {
  change: number;
  lastChange: number;
  sql: string;
};
