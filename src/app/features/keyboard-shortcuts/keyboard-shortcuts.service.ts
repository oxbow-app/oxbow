import { Service, signal } from '@angular/core';

/** Whether the Keyboard Shortcuts sheet is showing, opened from the menu or its shortcut. */
@Service()
export class KeyboardShortcutsService {
  readonly showing = signal(false);
}
