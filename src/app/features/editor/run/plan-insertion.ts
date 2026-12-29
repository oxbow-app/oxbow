import { Utf16Span } from '@editor/ipc/utf16-span';

/** Text to put into the editor and where `sql` itself sits inside it (relative to the insertion point). */
export type Insertion = { insert: string; span: Utf16Span };

/**
 * `sql` for insertion between `before` and `after` (the text around the cursor): when other code touches the
 * cursor on its line, the statement goes on a line of its own so it does not merge with it.
 */
export function planInsertion(before: string, after: string, sql: string): Insertion {
  const lead = /(^|\n)[ \t]*$/.test(before) ? '' : '\n';
  const trail = /^[ \t]*(\n|$)/.test(after) ? '' : '\n';
  return {
    insert: lead + sql + trail,
    span: { start: lead.length, end: lead.length + sql.length },
  };
}
