/** What a grid cell shows: a one-line, possibly shortened, text and its tone. */
export type CellDisplay = {
  text: string;
  tone: CellTone;
};

/** How a grid cell's value is colored and aligned; one per family of `Cell` types. */
export type CellTone =
  'null' | 'default' | 'number' | 'bool' | 'uuid' | 'date' | 'json' | 'bytes' | 'text' | 'other';
