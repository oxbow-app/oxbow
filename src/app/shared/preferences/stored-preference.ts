import { DOCUMENT, Signal, WritableSignal, inject, signal } from '@angular/core';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';

/**
 * One setting kept in `localStorage`, which every Oxbow window shares: `value` follows what any window stores, through
 * the `storage` event, so a change made in Settings reaches the main window at once. `parse` turns what is stored
 * (null when nothing is) into a valid value, so a missing or broken entry falls back to the default. Create it in an
 * injection context (a field of its service): it stops following other windows when that service is destroyed.
 */
export class StoredPreference<T> {
  private readonly state: WritableSignal<T>;

  readonly value: Signal<T>;

  constructor(
    private readonly key: string,
    private readonly parse: (stored: string | null) => T,
  ) {
    this.state = signal(this.read());
    this.value = this.state.asReadonly();
    listenUntilDestroyed(inject(DOCUMENT).defaultView, 'storage', (event) => {
      if (event.key === this.key) {
        this.state.set(this.read());
      }
    });
  }

  /** Stores `value`; null removes the entry, so the default applies again. */
  set(value: T): void {
    this.state.set(value);
    try {
      if (value === null) {
        localStorage.removeItem(this.key);
        return;
      }
      localStorage.setItem(this.key, String(value));
    } catch {
      // Without storage the choice lasts until Oxbow quits, in this window only.
    }
  }

  /** Removes the entry, so the default applies again, here and in every other window. */
  reset(): void {
    this.state.set(this.parse(null));
    try {
      localStorage.removeItem(this.key);
    } catch {
      // Without storage the default lasts until Oxbow quits, in this window only.
    }
  }

  private read(): T {
    try {
      return this.parse(localStorage.getItem(this.key));
    } catch {
      return this.parse(null);
    }
  }
}
