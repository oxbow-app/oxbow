import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
} from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import {
  bracketMatching,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from '@codemirror/language';
import { forceLinting } from '@codemirror/lint';
import { search, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState } from '@codemirror/state';
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from '@codemirror/view';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { Utf16Span } from '@editor/ipc/utf16-span';
import { FormatPlan, EditorErrorMark, SqlEditorHandle } from '@editor/models/sql-editor-handle';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlEditorOptions } from '@editor/models/sql-editor-options';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { planInsertion } from '@editor/run/plan-insertion';
import { buildSqlLanguage } from './build-sql-language';
import { sqlEditorTheme } from './editor-theme';
import { errorMarkField, setErrorRange } from './error-mark-field';
import { editorTooltips } from './editor-tooltips';
import { flashField, setFlashRange } from './flash-field';
import { sqlHighlightStyle } from './highlight-style';
import { runKeymap } from './run-keymap';
import { toErrorRange } from './to-error-range';
import { tableLinks } from './table-links';
import { tableLinkAt } from '@editor/links/table-link-at';
import { CheckContext, ScriptDiagnostics } from '@editor/diagnostics/script-diagnostics';
import { sqlDiagnostics } from './sql-diagnostics';

const FLASH_DURATION_MS = 350;

/** Builds the CodeMirror editor inside `options.parent`. Lives in the lazy chunk; see `loadSqlEditor`. */
export function createSqlEditor(options: SqlEditorOptions): SqlEditorHandle {
  const language = new Compartment();
  let destroyed = false;
  /** What table links and error checks resolve names with; `configureLanguage` keeps it current. */
  let catalog: CheckContext = {
    engine: options.engine,
    schema: options.schema,
    loadColumns: options.loadColumns,
  };
  const diagnostics = new ScriptDiagnostics(options.checkScript);

  /** The document as last turned into a string, so `setText` compares without copying the script again. */
  let currentText = options.text;
  const view = new EditorView({
    parent: options.parent,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        runKeymap(options.commands),
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        drawSelection(),
        history(),
        indentOnInput(),
        indentUnit.of('  '),
        bracketMatching(),
        closeBrackets(),
        // No kind icons: CodeMirror's are emoji and symbols unlike the app's; the detail names the kind.
        autocompletion({ icons: false }),
        editorTooltips(),
        search({ top: true }),
        keymap.of([
          ...closeBracketsKeymap,
          ...completionKeymap,
          ...searchKeymap,
          ...historyKeymap,
          ...defaultKeymap,
          indentWithTab,
        ]),
        language.of(buildSqlLanguage(options.engine, options.schema, options.loadColumns)),
        syntaxHighlighting(sqlHighlightStyle),
        errorMarkField,
        flashField,
        sqlDiagnostics((script) => diagnostics.diagnose(script, catalog)),
        tableLinks({
          linkAt: (sql, position) =>
            catalog.schema === undefined
              ? undefined
              : tableLinkAt(catalog.engine, sql, position, catalog.schema),
          isCommandKey: (event) => options.isCommandKey(event),
          open: (click) => options.onOpenTable(click),
        }),
        sqlEditorTheme,
        EditorView.updateListener.of((update) => {
          if (!update.docChanged) {
            return;
          }
          if (update.startState.field(errorMarkField).size > 0) {
            options.onErrorCleared();
          }
          currentText = update.state.doc.toString();
          options.onTextChange(currentText);
        }),
      ],
    }),
  });

  return {
    view,
    text: () => view.state.doc.toString(),
    cursor: () => view.state.selection.main.head,
    setText(text: string) {
      if (text === currentText) {
        return;
      }
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    },
    selection() {
      const { anchor, head } = view.state.selection.main;
      return { anchor, head };
    },
    configureLanguage(
      engine: EngineKind,
      schema: SqlSchemaNames | undefined,
      loadColumns: SqlColumnLoader | undefined,
    ) {
      catalog = { engine, schema, loadColumns };
      diagnostics.forget();
      view.dispatch({
        effects: language.reconfigure(buildSqlLanguage(engine, schema, loadColumns)),
      });
      forceLinting(view);
    },
    applyFormat(plan: FormatPlan) {
      view.dispatch({
        changes: { from: plan.from, to: plan.to, insert: plan.insert },
        selection: { anchor: plan.anchor, head: plan.head },
        scrollIntoView: true,
        userEvent: 'input.format',
      });
    },
    insertAtCursor(sql: string) {
      const { from, to } = view.state.selection.main;
      const { insert, span } = planInsertion(
        view.state.doc.sliceString(0, from),
        view.state.doc.sliceString(to),
        sql,
      );
      view.dispatch({
        changes: { from, to, insert },
        selection: { anchor: from + insert.length },
        scrollIntoView: true,
        userEvent: 'input.paste',
      });
      return { start: from + span.start, end: from + span.end };
    },
    select(span: Utf16Span) {
      view.dispatch({ selection: { anchor: span.start, head: span.end }, scrollIntoView: true });
    },
    setErrorMark(mark: EditorErrorMark | undefined) {
      const range = mark ? toErrorRange(mark, view.state.doc) : null;
      view.dispatch({ effects: setErrorRange.of(range) });
    },
    flash(span: Utf16Span) {
      const length = view.state.doc.length;
      const from = Math.min(Math.max(span.start, 0), length);
      const to = Math.min(Math.max(span.end, from), length);
      view.dispatch({ effects: setFlashRange.of({ from, to }) });
      setTimeout(() => {
        if (!destroyed) {
          view.dispatch({ effects: setFlashRange.of(null) });
        }
      }, FLASH_DURATION_MS);
    },
    focus: () => view.focus(),
    destroy() {
      destroyed = true;
      view.destroy();
    },
  };
}
