import { StateEffect, StateField } from '@codemirror/state';
import { Decoration, DecorationSet, EditorView } from '@codemirror/view';

/** A document range to highlight briefly, or `null` to remove the highlight. */
export type FlashRange = { from: number; to: number } | null;

export const setFlashRange = StateEffect.define<FlashRange>();

const flashMark = Decoration.mark({ class: 'cm-flash' });

/** The statement that was just sent to run; the wrapper clears it after a moment. */
export const flashField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(setFlashRange)) {
        const range = effect.value;
        return range && range.to > range.from ? Decoration.set([flashMark.range(range.from, range.to)]) : Decoration.none;
      }
    }
    return transaction.docChanged ? marks.map(transaction.changes) : marks;
  },
  provide: (field) => EditorView.decorations.from(field),
});
