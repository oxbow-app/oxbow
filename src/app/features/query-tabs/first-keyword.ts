/** Leading whitespace, `--`/`#` line comments, block comments and opening parentheses before the keyword. */
const LEADING_NOISE = /^(?:\s+|--[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/|\()*/;
const KEYWORD = /^[A-Za-z]+/;

/** The statement's first keyword in upper case ("SELECT", "UPDATE", "WITH"), or "SQL" when it has none. */
export function firstKeyword(sql: string): string {
  const rest = sql.replace(LEADING_NOISE, '');
  const keyword = KEYWORD.exec(rest)?.[0];
  return keyword === undefined ? 'SQL' : keyword.toUpperCase();
}
