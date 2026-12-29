import { Schema, applyWhen, disabled, required, schema, validate } from '@angular/forms/signals';
import { RestoreDraft } from '@backup/models/restore-draft';

/** What the Restore form checks against, read when it validates. */
export type RestoreRules = {
  /** The databases the server already has: a new one cannot take their names. */
  taken: () => readonly string[];
  /** Whether the connection is protected, so the target's name must be typed to confirm. */
  confirms: () => boolean;
  /** The name of the database the restore goes into. */
  target: () => string;
  /** Whether the restore runs, which locks the form. */
  running: () => boolean;
};

/**
 * Validation for the Restore sheet: a new database needs a name no other database has, and a protected
 * connection needs the target's name typed exactly. Nothing changes while the restore runs.
 */
export function restoreSchema(rules: RestoreRules): Schema<RestoreDraft> {
  return schema<RestoreDraft>((path) => {
    disabled(path, { when: () => rules.running() });
    applyWhen(
      path,
      ({ valueOf }) => valueOf(path.destination) === 'new',
      (draft) => {
        required(draft.newDatabase, { message: 'Name the new database.' });
        validate(draft.newDatabase, ({ value }) =>
          rules.taken().includes(value().trim())
            ? { kind: 'databaseExists', message: 'A database has this name. Choose another one.' }
            : undefined,
        );
      },
    );
    validate(path.confirmation, ({ value }) =>
      !rules.confirms() || value() === rules.target()
        ? undefined
        : { kind: 'notConfirmed', message: `Type ${rules.target()} to confirm.` },
    );
  });
}
