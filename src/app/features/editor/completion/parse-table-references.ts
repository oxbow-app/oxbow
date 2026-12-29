import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlToken } from '@editor/models/sql-token';
import { TableReference } from '@editor/models/table-reference';
import { tokenizeSql } from './tokenize-sql';

/** Words that end a table reference, so they are never read as its alias (`FROM orders WHERE ...`). */
const NOT_AN_ALIAS = new Set(
  (
    'where on using join inner left right full cross natural outer straight_join group order limit offset ' +
    'having union intersect except minus set values select from fetch for window returning partition ' +
    'tablesample lateral force ignore use into with when then else end and or not window qualify'
  ).split(' '),
);

/** Words that introduce a list of table references. `into` and `update` take one table and no alias list. */
const TABLE_INTRODUCERS = new Set(['from', 'join', 'update', 'into']);

/**
 * The tables the statement under `cursor` reads from or writes to, with their aliases: every `FROM`/`JOIN`
 * (including comma lists, `AS`, schema-qualified names and quoted names), `UPDATE` and `INSERT INTO`.
 * Subqueries, functions and CTE names have no table, so they are skipped. Aliases inside subqueries are
 * visible statement-wide, a simplification the autocomplete tolerates.
 */
export function parseTableReferences(
  engine: EngineKind,
  sql: string,
  cursor: number,
): TableReference[] {
  const tokens = statementTokens(tokenizeSql(engine, sql), cursor);
  const references: TableReference[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const word = tokens[i];
    if (word.kind !== 'word' || !TABLE_INTRODUCERS.has(word.text.toLowerCase())) {
      continue;
    }
    const keyword = word.text.toLowerCase();
    if (isNotTableList(keyword, tokens[i - 1])) {
      continue;
    }
    let next = i + 1;
    do {
      const parsed = parseReference(tokens, next, keyword !== 'into');
      if (parsed.reference) {
        references.push(parsed.reference);
      }
      next = parsed.next;
    } while (keyword === 'from' && isComma(tokens[next++]));
  }
  return references;
}

/** `FOR UPDATE`, `ON UPDATE CASCADE`, `DO UPDATE SET` and `IS DISTINCT FROM` use the words without naming a table. */
function isNotTableList(keyword: string, before: SqlToken | undefined): boolean {
  if (before?.kind !== 'word') {
    return false;
  }
  const previous = before.text.toLowerCase();
  return keyword === 'update'
    ? ['for', 'on', 'do'].includes(previous)
    : keyword === 'from' && previous === 'distinct';
}

/** The tokens of the `;`-separated statement the cursor is in (at its end counts as inside). */
function statementTokens(tokens: SqlToken[], cursor: number): SqlToken[] {
  let from = 0;
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token.kind !== 'punct' || token.text !== ';') {
      continue;
    }
    if (token.start >= cursor) {
      return tokens.slice(from, i);
    }
    from = i + 1;
  }
  return tokens.slice(from);
}

type Parsed = { reference: TableReference | undefined; next: number };

/** Reads one table reference at `at`; `next` is where the caller goes on (after the alias, if any). */
function parseReference(tokens: SqlToken[], at: number, allowAlias: boolean): Parsed {
  let i = at;
  if (isWord(tokens[i], 'only')) {
    i++;
  }
  if (isPunct(tokens[i], '(')) {
    const after = skipParentheses(tokens, i);
    return { reference: undefined, next: skipAlias(tokens, after) };
  }
  const name = readQualifiedName(tokens, i);
  if (name === undefined) {
    return { reference: undefined, next: i };
  }
  i = name.next;
  if (allowAlias && isPunct(tokens[i], '(')) {
    // A function call such as `generate_series(1, 3) AS n`: no table behind it.
    return { reference: undefined, next: skipAlias(tokens, skipParentheses(tokens, i)) };
  }
  const reference = (alias: string | undefined): TableReference => ({
    schema: name.parts.length > 1 ? name.parts[name.parts.length - 2] : undefined,
    table: name.parts[name.parts.length - 1],
    alias,
  });
  if (!allowAlias) {
    return { reference: reference(undefined), next: i };
  }
  const alias = readAlias(tokens, i);
  return { reference: reference(alias?.name), next: alias ? alias.next : i };
}

/** `a`, `a.b` or `a.b.c`, each part a word or a quoted name. */
function readQualifiedName(
  tokens: SqlToken[],
  at: number,
): { parts: string[]; next: number } | undefined {
  const parts: string[] = [];
  let i = at;
  while (isName(tokens[i])) {
    parts.push(tokens[i].value);
    i++;
    if (!isPunct(tokens[i], '.')) {
      break;
    }
    i++;
  }
  return parts.length === 0 ? undefined : { parts, next: i };
}

/** `AS alias` or a bare `alias` that is not a clause keyword, and an optional `(column, ...)` list after it. */
function readAlias(tokens: SqlToken[], at: number): { name: string; next: number } | undefined {
  let i = at;
  const explicit = isWord(tokens[i], 'as');
  if (explicit) {
    i++;
  }
  const token = tokens[i];
  if (
    !isName(token) ||
    (!explicit && token.kind === 'word' && NOT_AN_ALIAS.has(token.text.toLowerCase()))
  ) {
    return undefined;
  }
  i++;
  if (isPunct(tokens[i], '(')) {
    i = skipParentheses(tokens, i);
  }
  return { name: token.value, next: i };
}

function skipAlias(tokens: SqlToken[], at: number): number {
  return readAlias(tokens, at)?.next ?? at;
}

/** The index after the `)` that closes the `(` at `at`, or the end when unbalanced. */
function skipParentheses(tokens: SqlToken[], at: number): number {
  let depth = 0;
  for (let i = at; i < tokens.length; i++) {
    if (isPunct(tokens[i], '(')) {
      depth++;
    } else if (isPunct(tokens[i], ')') && --depth === 0) {
      return i + 1;
    }
  }
  return tokens.length;
}

function isName(token: SqlToken | undefined): token is SqlToken {
  return token !== undefined && (token.kind === 'word' || token.kind === 'quoted');
}

function isWord(token: SqlToken | undefined, word: string): boolean {
  return token?.kind === 'word' && token.text.toLowerCase() === word;
}

function isPunct(token: SqlToken | undefined, text: string): boolean {
  return token?.kind === 'punct' && token.text === text;
}

function isComma(token: SqlToken | undefined): boolean {
  return isPunct(token, ',');
}
