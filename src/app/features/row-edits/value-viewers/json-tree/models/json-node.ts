/**
 * A parsed JSON value that keeps what `JSON.parse` would lose: the key order as written (integer-like keys
 * included) and each number's exact text (a 20-digit id stays whole). `text` is the value as JSON: a string
 * keeps its quotes and escapes.
 */
export type JsonNode =
  | { kind: 'object'; entries: JsonEntry[] }
  | { kind: 'array'; items: JsonNode[] }
  | { kind: 'string'; text: string; value: string }
  | { kind: 'number' | 'boolean' | 'null'; text: string };

/** One member of an object. */
export type JsonEntry = { key: string; node: JsonNode };

/** A step from a node to one of its children: an object key or an array index. */
export type JsonStep = string | number;
