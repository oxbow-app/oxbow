import { Prec } from '@codemirror/state';
import { keymap } from '@codemirror/view';
import { SqlEditorCommands } from '@editor/models/sql-editor-options';

/**
 * ⌘↵ runs the current statement (or the selection), ⇧⌘↵ all of them, ⌘E shows the plan of the current
 * statement, ⌘. cancels, ⇧⌥F formats. Highest
 * precedence: ⌘↵ is "insert blank line" by default.
 */
export function runKeymap(commands: SqlEditorCommands) {
  return Prec.highest(
    keymap.of([
      { key: 'Mod-Enter', preventDefault: true, run: () => (commands.runCurrent(), true) },
      { key: 'Shift-Mod-Enter', preventDefault: true, run: () => (commands.runAll(), true) },
      { key: 'Mod-e', preventDefault: true, run: () => (commands.explain(), true) },
      { key: 'Mod-.', preventDefault: true, run: () => (commands.cancel(), true) },
      { key: 'Shift-Alt-f', preventDefault: true, run: () => (commands.format(), true) },
    ]),
  );
}
