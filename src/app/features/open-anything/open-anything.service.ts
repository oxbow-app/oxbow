import { Service, signal } from '@angular/core';

/** Whether Open Anything (⌘P) is showing. The window renders it; the menu and the shortcut toggle it. */
@Service()
export class OpenAnythingService {
  readonly showing = signal(false);

  toggle(): void {
    this.showing.update((showing) => !showing);
  }
}
