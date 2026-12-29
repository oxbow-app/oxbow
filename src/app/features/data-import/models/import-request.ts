/** What the Import Data sheet opens on: a file already chosen, and where it may go. */
export type ImportRequest = {
  sessionId: string;
  path: string;
  /** The schema (or MySQL database) the table is in or goes into. */
  schema: string;
  /** The table to import into; null to start on a new table. */
  table: string | null;
  /** The schema's tables, to pick another one. */
  tables: readonly string[];
};
