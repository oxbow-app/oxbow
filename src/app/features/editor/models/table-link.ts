/** A catalog table named in the editor text, by its real name, and where its name sits (UTF-16, `to` exclusive). */
export type TableLink = {
  schema: string;
  table: string;
  from: number;
  to: number;
};

/** A ⌘-click on a table name: the table, and whether ⌥ asked for its structure instead of its rows. */
export type TableLinkClick = {
  schema: string;
  table: string;
  structure: boolean;
};
