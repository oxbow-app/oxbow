import { LRLanguage } from '@codemirror/language';
import { Input, parseMixed, SyntaxNode, SyntaxNodeRef } from '@lezer/common';

/** Keywords a dollar-quoted body follows: `CREATE FUNCTION … AS $$ … $$` and `DO $$ … $$`. */
const BODY_KEYWORDS: ReadonlySet<string> = new Set(['as', 'do']);

/**
 * `language` with the dollar-quoted body of a PostgreSQL function, procedure or `DO` block parsed as SQL
 * too, so it is highlighted like the rest of the script instead of as one long string. Only a dollar-quoted
 * string right after `AS` or `DO` counts as a body; `SELECT $$text$$` stays a string. The dollar tags
 * themselves keep the string color.
 */
export function withSqlRoutineBodies(language: LRLanguage): LRLanguage {
  const nested: LRLanguage = language.configure({
    wrap: parseMixed((node, input) => {
      const body = bodyRange(node, input);
      // The body is parsed by this same language, so a body inside a body is SQL as well.
      return body === null ? null : { parser: nested.parser, overlay: [body] };
    }),
  });
  return nested;
}

/** The text between a body's dollar tags, or null when `node` is not a dollar-quoted body. */
function bodyRange(node: SyntaxNodeRef, input: Input): { from: number; to: number } | null {
  if (node.name !== 'String' || input.read(node.from, node.from + 1) !== '$') {
    return null;
  }
  if (!followsBodyKeyword(node.node, input)) {
    return null;
  }
  const text = input.read(node.from, node.to);
  const tagEnd = text.indexOf('$', 1);
  if (tagEnd < 0) {
    return null;
  }
  const tag = text.slice(0, tagEnd + 1);
  const closed = text.length >= 2 * tag.length && text.endsWith(tag);
  const from = node.from + tag.length;
  const to = closed ? node.to - tag.length : node.to;
  return from < to ? { from, to } : null;
}

function followsBodyKeyword(node: SyntaxNode, input: Input): boolean {
  let previous = node.prevSibling;
  while (previous !== null && previous.name.endsWith('Comment')) {
    previous = previous.prevSibling;
  }
  if (previous === null || previous.name !== 'Keyword') {
    return false;
  }
  return BODY_KEYWORDS.has(input.read(previous.from, previous.to).toLowerCase());
}
