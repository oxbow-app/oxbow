import type { Extension } from '@codemirror/state';
import { EditorView, tooltips } from '@codemirror/view';

/**
 * Editor tooltips (error hovers, completion) live in `document.body`, so the toolbar above the editor never
 * covers them, and they prefer to stay inside the editor's own height: a hover on the first line, which
 * opens above its line, flips below it when there is no room above within the editor.
 */
export function editorTooltips(): Extension {
  return tooltips({
    parent: document.body,
    tooltipSpace: (view: EditorView) => {
      const editor = view.dom.getBoundingClientRect();
      return { top: editor.top, bottom: editor.bottom, left: 0, right: window.innerWidth };
    },
  });
}
