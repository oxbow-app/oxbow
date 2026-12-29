import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlToken } from '@editor/models/sql-token';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

const WORD_CHAR = /[\p{L}\p{N}_$]/u;
const DOLLAR_TAG = /^\$[\p{L}_][\p{L}\p{N}_]*\$|^\$\$/u;

/**
 * Splits SQL into words, quoted names, strings and single-character punctuation, skipping comments (`--`,
 * `/* *\/`, and `#` in MySQL). Handles `''` and (MySQL) backslash escapes, PostgreSQL dollar quotes and
 * `"name"` (PostgreSQL) or `` `name` `` (MySQL) quoted names. An unterminated string or comment runs to the end.
 */
export function tokenizeSql(engine: EngineKind, sql: string): SqlToken[] {
  const tokens: SqlToken[] = [];
  const traits = ENGINE_TRAITS[engine];
  let i = 0;
  while (i < sql.length) {
    const char = sql[i];
    if (/\s/.test(char)) {
      i++;
      continue;
    }
    if (char === '-' && sql[i + 1] === '-') {
      i = endOfLine(sql, i);
      continue;
    }
    if (char === '#' && traits.hashComments) {
      i = endOfLine(sql, i);
      continue;
    }
    if (char === '/' && sql[i + 1] === '*') {
      const close = sql.indexOf('*/', i + 2);
      i = close === -1 ? sql.length : close + 2;
      continue;
    }
    if (char === "'") {
      const end = endOfQuoted(sql, i, "'", traits.backslashEscapes, false);
      tokens.push({ kind: 'string', text: sql.slice(i, end), value: '', start: i, end });
      i = end;
      continue;
    }
    if (char === '$' && traits.dollarQuotes) {
      const tag = DOLLAR_TAG.exec(sql.slice(i))?.[0];
      if (tag !== undefined) {
        const close = sql.indexOf(tag, i + tag.length);
        const end = close === -1 ? sql.length : close + tag.length;
        tokens.push({ kind: 'string', text: sql.slice(i, end), value: '', start: i, end });
        i = end;
        continue;
      }
    }
    const quote = traits.identifierQuote;
    if (char === quote || (traits.doubleQuotedStrings && char === '"')) {
      const isString = char !== quote;
      const end = endOfQuoted(sql, i, char, traits.backslashEscapes && isString, !isString);
      const text = sql.slice(i, end);
      const closed = text.length >= 2 && text.endsWith(char);
      const inner = text.slice(1, closed ? -1 : undefined).replaceAll(char + char, char);
      tokens.push(
        isString
          ? { kind: 'string', text, value: '', start: i, end }
          : { kind: 'quoted', text, value: inner, start: i, end },
      );
      i = end;
      continue;
    }
    if (WORD_CHAR.test(char)) {
      let end = i + 1;
      while (end < sql.length && WORD_CHAR.test(sql[end])) {
        end++;
      }
      const text = sql.slice(i, end);
      tokens.push({ kind: 'word', text, value: text, start: i, end });
      i = end;
      continue;
    }
    tokens.push({ kind: 'punct', text: char, value: char, start: i, end: i + 1 });
    i++;
  }
  return tokens;
}

function endOfLine(sql: string, from: number): number {
  const newline = sql.indexOf('\n', from);
  return newline === -1 ? sql.length : newline;
}

/**
 * The index after the closing `quote` of the quoted text starting at `from`. When unterminated it runs to the end
 * of `sql`, or of the line for a quoted name (names do not span lines, so a missing quote does not eat the rest).
 */
function endOfQuoted(
  sql: string,
  from: number,
  quote: string,
  backslashEscapes: boolean,
  endsAtNewline: boolean,
): number {
  let i = from + 1;
  while (i < sql.length) {
    if (endsAtNewline && sql[i] === '\n') {
      return i;
    }
    if (backslashEscapes && sql[i] === '\\') {
      i += 2;
      continue;
    }
    if (sql[i] === quote) {
      if (sql[i + 1] === quote) {
        i += 2;
        continue;
      }
      return i + 1;
    }
    i++;
  }
  return sql.length;
}
