import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { ConditionWord, conditionFunctions, conditionKeywords } from './condition-vocabulary';
import { formatIdentifier } from './quote-identifier';

/** One suggestion: what the list shows, and the text that replaces the word being typed. */
export type ConditionSuggestion = {
  label: string;
  detail?: string;
  /** `recent` is a whole filter used before, which replaces the text instead of the word (see the table filter). */
  kind: 'column' | 'keyword' | 'function' | 'recent';
  insert: string;
  /** Where the caret goes inside `insert` (the first `${}` of a snippet); its end otherwise. */
  caret: number;
};

/** The suggestions for the word ending at the caret, and the range of text they replace. */
export type ConditionSuggestions = { from: number; to: number; items: ConditionSuggestion[] };

const WORD_BEFORE = /[\p{L}\p{N}_$]*$/u;
const WORD_AFTER = /^[\p{L}\p{N}_$]*/u;
const MAX_ITEMS = 50;

/**
 * Suggestions for a `WHERE` condition typed in a plain text field: the table's columns (primary key first,
 * quoted when the engine needs it), then keywords and operators, then common functions, keeping those that
 * start with the word at the caret. Nothing inside a string literal, and nothing on an empty word unless
 * `explicit` (Ctrl-Space).
 */
export function conditionSuggestions(
  engine: EngineKind,
  columns: readonly ColumnMeta[],
  text: string,
  caret: number,
  explicit = false,
): ConditionSuggestions | null {
  const before = text.slice(0, caret);
  if (insideString(before)) {
    return null;
  }
  const typed = WORD_BEFORE.exec(before)?.[0] ?? '';
  if (typed === '' && !explicit) {
    return null;
  }
  const needle = typed.toLowerCase();
  const matches = (label: string) => label.toLowerCase().startsWith(needle) && label.toLowerCase() !== needle;
  const items = [
    ...[...columns]
      .sort((a, b) => Number(b.isPrimaryKey) - Number(a.isPrimaryKey))
      .filter((column) => matches(column.name))
      .map((column): ConditionSuggestion => {
        const insert = formatIdentifier(engine, column.name);
        return { label: column.name, detail: column.typeName, kind: 'column', insert, caret: insert.length };
      }),
    ...conditionKeywords(engine).filter((word) => matches(word.label)).map((word) => fromWord(word, 'keyword')),
    ...conditionFunctions(engine).filter((word) => matches(word.label)).map((word) => fromWord(word, 'function')),
  ].slice(0, MAX_ITEMS);
  if (items.length === 0) {
    return null;
  }
  const after = WORD_AFTER.exec(text.slice(caret))?.[0] ?? '';
  return { from: caret - typed.length, to: caret + after.length, items };
}

/** The text and caret after accepting `item` in place of `from`–`to`. */
export function acceptSuggestion(
  text: string,
  suggestions: Pick<ConditionSuggestions, 'from' | 'to'>,
  item: ConditionSuggestion,
): { text: string; caret: number } {
  return {
    text: text.slice(0, suggestions.from) + item.insert + text.slice(suggestions.to),
    caret: suggestions.from + item.caret,
  };
}

function fromWord(word: ConditionWord, kind: 'keyword' | 'function'): ConditionSuggestion {
  if (word.snippet === undefined) {
    return { label: word.label, detail: word.detail, kind, insert: word.label, caret: word.label.length };
  }
  const caret = word.snippet.indexOf('${}');
  const insert = word.snippet.replaceAll('${}', '');
  return { label: word.label, detail: word.detail, kind, insert, caret: caret === -1 ? insert.length : caret };
}

/** Whether `before` ends inside a single-quoted string literal (an odd count of unescaped quotes). */
function insideString(before: string): boolean {
  return (before.replaceAll("''", '').match(/'/g)?.length ?? 0) % 2 === 1;
}
