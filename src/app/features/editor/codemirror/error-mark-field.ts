import { StateEffect, StateField } from '@codemirror/state';
import { Decoration, DecorationSet, EditorView } from '@codemirror/view';

/** An error range or line (document positions), or `null` to clear it. */
export type ErrorRange = { from: number; to: number; wholeLine: boolean } | null;

export const setErrorRange = StateEffect.define<ErrorRange>();

const rangeMark = Decoration.mark({ class: 'cm-error-range' });
const lineMark = Decoration.line({ class: 'cm-error-line' });

/** Holds the error decoration; any edit to the document drops it. */
export const errorMarkField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    for (const effect of transaction.effects) {
      if (!effect.is(setErrorRange)) {
        continue;
      }
      const range = effect.value;
      if (!range) {
        return Decoration.none;
      }
      return range.wholeLine
        ? Decoration.set([lineMark.range(range.from)])
        : Decoration.set([rangeMark.range(range.from, range.to)]);
    }
    return transaction.docChanged ? Decoration.none : marks;
  },
  provide: (field) => EditorView.decorations.from(field),
});
