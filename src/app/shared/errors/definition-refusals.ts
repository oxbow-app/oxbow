import { DefinitionRefusal } from '@core/ipc/errors/definition-refusal';

/** What each refused definition says. */
export const DEFINITION_REFUSALS: Record<DefinitionRefusal, string> = {
  notEditable: 'Objects of this kind can’t be edited on this database.',
  empty: 'The definition is empty. Write the CREATE statement to apply.',
  otherObject:
    'The definition must create this same object. To create another one, use a query tab.',
};
