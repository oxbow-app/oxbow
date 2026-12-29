import { applyEach, disabled, schema, validate } from '@angular/forms/signals';
import { ParametersDraft } from '@query-parameters/models/parameter-entry';
import { NUMBER_TEXT } from '@query-parameters/to-parameter-cells';

/** Rules of the Parameters panel: a parameter sent as a number needs one, and one sent as NULL has no text. */
export const parametersSchema = schema<ParametersDraft>((path) => {
  applyEach(path.entries, (entry) => {
    disabled(entry.value, { when: ({ valueOf }) => valueOf(entry.type) === 'null' });
    validate(entry.value, ({ value, valueOf }) =>
      valueOf(entry.type) !== 'number' || NUMBER_TEXT.test(value().trim())
        ? undefined
        : { kind: 'notNumber', message: 'Enter a number, or send it as text.' },
    );
  });
});
