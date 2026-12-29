import { defaultKeymap } from '@codemirror/commands';
import { syntaxHighlighting } from '@codemirror/language';
import { search, searchKeymap } from '@codemirror/search';
import { EditorState } from '@codemirror/state';
import { drawSelection, EditorView, keymap, lineNumbers } from '@codemirror/view';
import { SqlViewerHandle } from '@editor/models/sql-viewer-handle';
import { SqlViewerOptions } from '@editor/models/sql-viewer-options';
import { buildSqlLanguage } from './build-sql-language';
import { sqlEditorTheme } from './editor-theme';
import { sqlHighlightStyle } from './highlight-style';

/**
 * The viewer grows with its text, so its scroller is a flex item sized by its content, and WebKit does not
 * always count a horizontal scrollbar that appears later: on some keystrokes it covered the last line. A
 * scrollbar that is always there is counted from the start, and the height stays put as lines grow. A viewer
 * that wraps its lines never scrolls sideways, so it has none.
 */
const viewerTheme = EditorView.theme({ '.cm-scroller': { overflowX: 'scroll' } });

/**
 * Builds a read-only CodeMirror view: the editor's language, highlighting and theme, with selection, copy
 * and search but no editing. Lives in the lazy chunk; see `loadSqlViewer`.
 */
export function createSqlViewer(options: SqlViewerOptions): SqlViewerHandle {
  const view = new EditorView({
    parent: options.parent,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        EditorState.readOnly.of(true),
        lineNumbers(),
        drawSelection(),
        search({ top: true }),
        keymap.of([...searchKeymap, ...defaultKeymap]),
        buildSqlLanguage(options.engine, undefined),
        syntaxHighlighting(sqlHighlightStyle),
        sqlEditorTheme,
        options.wrapLines ? EditorView.lineWrapping : viewerTheme,
      ],
    }),
  });

  return {
    setText(text: string) {
      if (text === view.state.doc.toString()) {
        return;
      }
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    },
    destroy: () => view.destroy(),
  };
}
