import { syntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';

/** A range of the document, as offsets. */
export type TextSpan = { from: number; to: number };

/**
 * The part of the script that holds the statement at `pos`, from the editor's syntax tree, so the
 * autocompletion reads one statement instead of the whole script on every word. It runs from the start of the
 * top-level statement at or before `pos` to the end of the one at or after it: between two statements it takes
 * both, and the caller still splits at `;`. While the parser has not reached `pos` (a long script just opened),
 * it is the whole document.
 */
export function statementSpanAt(state: EditorState, pos: number): TextSpan {
  const whole = { from: 0, to: state.doc.length };
  const tree = syntaxTree(state);
  const statement = tree.topNode.cursor();
  if (tree.length < pos || !statement.firstChild()) {
    return whole;
  }
  let from = 0;
  do {
    if (statement.from <= pos) {
      from = statement.from;
    }
    if (statement.to >= pos) {
      return { from, to: statement.to };
    }
  } while (statement.nextSibling());
  return { from, to: whole.to };
}
