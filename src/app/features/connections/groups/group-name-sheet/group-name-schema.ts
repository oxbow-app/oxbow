import { Schema, schema, validate } from '@angular/forms/signals';
import { foldText } from '@connections/search/fold-text';
import { GroupNameDraft } from '@connections/groups/models/group-name-draft';

/**
 * Validation for a group's name: it needs one (spaces alone are none), and no other group may have it, ignoring
 * case and accents, so Move to Group ▸ never lists two alike. `taken` gives the names of the other groups.
 */
export function groupNameSchema(taken: () => readonly string[]): Schema<GroupNameDraft> {
  return schema<GroupNameDraft>((path) => {
    validate(path.name, ({ value }) => {
      const name = foldText(value().trim());
      if (name === '') {
        return { kind: 'required', message: 'Name the folder.' };
      }
      return taken().some((other) => foldText(other.trim()) === name)
        ? { kind: 'groupNameTaken', message: 'Another folder has this name.' }
        : undefined;
    });
  });
}
