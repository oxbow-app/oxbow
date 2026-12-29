import { Text } from '@codemirror/state';
import { EditorErrorMark } from '@editor/models/sql-editor-handle';
import { ErrorRange } from './error-mark-field';

/**
 * Resolves a mark against the current document, clamping to its bounds. An empty span or an out-of-range
 * line falls back to the line it points at, or to nothing when the document has no such line.
 */
export function toErrorRange(mark: EditorErrorMark, doc: Text): ErrorRange {
  if ('line' in mark) {
    if (mark.line < 1 || mark.line > doc.lines) {
      return null;
    }
    return { from: doc.line(mark.line).from, to: doc.line(mark.line).to, wholeLine: true };
  }
  const from = Math.min(Math.max(mark.span.start, 0), doc.length);
  const to = Math.min(Math.max(mark.span.end, from), doc.length);
  if (to > from) {
    return { from, to, wholeLine: false };
  }
  const line = doc.lineAt(from);
  return { from: line.from, to: line.to, wholeLine: true };
}
