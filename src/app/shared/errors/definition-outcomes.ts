import { DefinitionOutcome } from '@core/ipc/errors/definition-outcome';

/** What a failed definition left behind, after the server's error. */
export const DEFINITION_OUTCOMES: Record<DefinitionOutcome, string> = {
  unchanged: 'Nothing was changed.',
  restored: 'Its previous definition was created again.',
  dropped:
    'Its previous definition couldn’t be created again, so the object no longer exists. Discard puts it back in the editor, to apply it again.',
  partial: 'The object has its new definition, but the statements after it didn’t run.',
};
