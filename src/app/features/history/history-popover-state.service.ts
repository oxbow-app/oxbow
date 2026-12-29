import { Service, signal } from '@angular/core';

/**
 * Whether the History popover is open. A root service because ⌘Y is handled by the query tab while the
 * popover lives in the window toolbar.
 */
@Service()
export class HistoryPopoverStateService {
  private readonly openState = signal(false);

  readonly isOpen = this.openState.asReadonly();

  toggle(): void {
    this.openState.update((open) => !open);
  }

  /** Mirrors the browser: the popover opened or closed on its own (Esc, a click outside). */
  set(open: boolean): void {
    this.openState.set(open);
  }

  close(): void {
    this.openState.set(false);
  }
}
