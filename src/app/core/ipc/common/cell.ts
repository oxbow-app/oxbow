/**
 * One value of a result set (Rust `domain::Cell`), tagged by `type`.
 *
 * - `int`: a JSON number when it is a safe integer (within ±(2^53 − 1)), otherwise a string of its digits,
 *   so a value is never rounded. Tell the cases apart with `typeof`.
 * - `float`: a number, or `'NaN'`, `'Infinity'`, `'-Infinity'` (JSON has no number for them).
 * - `bytes`: lowercase hex.
 * - `json`: the server's text, never parsed (big numbers and key order survive).
 * - `decimal`, dates and times: the engine's canonical text.
 */
export type Cell =
  | { type: 'null' }
  | { type: 'bool'; value: boolean }
  | { type: 'int'; value: number | string }
  | { type: 'float'; value: number | 'NaN' | 'Infinity' | '-Infinity' }
  | { type: 'decimal'; value: string }
  | { type: 'text'; value: string }
  | { type: 'bytes'; value: string }
  | { type: 'json'; value: string }
  | { type: 'uuid'; value: string }
  | { type: 'date'; value: string }
  | { type: 'time'; value: string }
  | { type: 'timestamp'; value: string }
  | { type: 'timestampTz'; value: string }
  | { type: 'array'; value: Cell[] }
  | { type: 'other'; value: { typeName: string; text: string } };
