/**
 * Where the user left the tables of one schema's diagram, by table name (Rust `domain::DiagramLayout`).
 * Tables without a position are placed by the automatic layout.
 */
export type DiagramLayout = {
  positions: Record<string, TablePosition>;
};

/** The top left corner of a table in a diagram, in pixels at 100 % zoom (Rust `domain::TablePosition`). */
export type TablePosition = {
  x: number;
  y: number;
};
