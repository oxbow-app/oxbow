import { EditorView } from '@codemirror/view';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { Utf16Span } from '@editor/ipc/utf16-span';
import { SqlColumnLoader } from './sql-column-loader';
import { SqlSchemaNames } from './sql-schema-names';

/** The live CodeMirror editor, seen from the Angular wrapper. Only the wrapper holds one. */
export type SqlEditorHandle = {
  /** The underlying view; exposed so tests can dispatch key events and commands through it. */
  readonly view: EditorView;
  text(): string;
  /** Cursor position as a string index. */
  cursor(): number;
  /** The main selection; `anchor` equals `head` when nothing is selected. */
  selection(): TextSelection;
  setText(text: string): void;
  configureLanguage(
    engine: EngineKind,
    schema: SqlSchemaNames | undefined,
    loadColumns: SqlColumnLoader | undefined,
  ): void;
  setErrorMark(mark: EditorErrorMark | undefined): void;
  flash(span: Utf16Span): void;
  /** Applies a format as one undoable edit. */
  applyFormat(plan: FormatPlan): void;
  /**
   * Inserts `sql` at the cursor (replacing the selection), on a line of its own when other code shares the
   * cursor's line. Returns where `sql` itself now sits; the cursor moves after it.
   */
  insertAtCursor(sql: string): Utf16Span;
  /** Selects the text between two string indexes. */
  select(span: Utf16Span): void;
  focus(): void;
  destroy(): void;
};

/**
 * Where a failed statement went wrong: a character range (UTF-16, as in the editor text) or a whole line
 * (1-based). The editor underlines a range and tints a line with the danger color until the text is edited.
 */
export type EditorErrorMark = { span: Utf16Span } | { line: number };

/** How to apply a format: replace `from`..`to` with `insert`, then put the selection at `anchor`..`head`. */
export type FormatPlan = {
  from: number;
  to: number;
  insert: string;
  anchor: number;
  head: number;
};

/** A selection in the editor text: where it starts and where the cursor (head) is. Equal when empty. */
export type TextSelection = {
  anchor: number;
  head: number;
};
