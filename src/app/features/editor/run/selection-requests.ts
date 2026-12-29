import { Utf16Span } from '@editor/ipc/utf16-span';
import { StatementRequest } from '@editor/models/statement-request';

/**
 * The statements of a selection as run requests, with spans in editor offsets. `spans` are the splitter's
 * output for the selected text alone (offsets inside the selection), `from` is where the selection starts in
 * the document.
 */
export function selectionRequests(
  text: string,
  from: number,
  spans: readonly Utf16Span[],
): StatementRequest[] {
  return spans.map((span) => ({
    sql: text.slice(from + span.start, from + span.end),
    span: { start: from + span.start, end: from + span.end },
  }));
}
