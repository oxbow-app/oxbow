/** Which rows of a buffered result to export (Rust `services::ResultScope`). Indices count from 0. */
export type ResultScope =
  | { kind: 'page'; offset: number; size: number }
  | { kind: 'all' }
  | { kind: 'rows'; indices: number[] };
