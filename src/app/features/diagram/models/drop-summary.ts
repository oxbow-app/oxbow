/** What a batch of schema changes drops, to ask before applying it: their data goes with them. */
export type DropSummary = {
  tables: number;
  columns: number;
};
