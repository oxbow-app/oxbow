import { Signal, WritableSignal, linkedSignal } from '@angular/core';

/**
 * Whether a folded part of the connection form is open. Each form starts with it open only when one of `reveals`
 * holds (the connection already uses it), and later opens it again whenever one of them turns true (a URL fills
 * it, a test fails on it). In between it stays as the user left it, so folding a filled part sticks.
 */
export function disclosureState(
  formKey: Signal<string>,
  reveals: readonly Signal<boolean>[],
): WritableSignal<boolean> {
  return linkedSignal<{ formKey: string; reveals: boolean[] }, boolean>({
    source: () => ({ formKey: formKey(), reveals: reveals.map((reveal) => reveal()) }),
    computation: (source, previous) => {
      if (previous === undefined || previous.source.formKey !== source.formKey) {
        return source.reveals.some((reveal) => reveal);
      }
      const turnedOn = source.reveals.some(
        (reveal, index) => reveal && !previous.source.reveals[index],
      );
      return turnedOn || previous.value;
    },
  });
}
