/**
 * A piece of SQL the autocomplete cares about. Comments are dropped; a string is one `string` token whatever
 * it holds. `value` is the unquoted name for a `word` or `quoted` token.
 */
export type SqlToken = {
  kind: 'word' | 'quoted' | 'string' | 'punct';
  text: string;
  value: string;
  start: number;
  end: number;
};
