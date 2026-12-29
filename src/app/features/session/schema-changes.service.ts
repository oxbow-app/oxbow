import { DestroyRef, Service, inject, signal } from '@angular/core';

/** Called when the structure may have changed, with who changed it (null: unknown or the sidebar's Refresh). */
type SchemaChangeListener = (origin: object | null) => void;

/**
 * Counts the times the database structure may have changed: the sidebar's Refresh, or a statement the backend
 * says changes the schema (`CREATE`, `ALTER`, `DROP`...). What shows the structure (the sidebar, the editor's
 * autocompletion) loads it again: caches key on `generation`, and loaded views reload in `onChange`, which keeps
 * what they show while the new structure loads. `origin` is who made the last change, so a view that already
 * loaded it (the diagram after Apply) can skip loading it again.
 */
@Service()
export class SchemaChangesService {
  private readonly count = signal(0);
  private readonly by = signal<object | null>(null);
  private listeners: readonly SchemaChangeListener[] = [];

  readonly generation = this.count.asReadonly();
  readonly origin = this.by.asReadonly();

  notify(origin: object | null = null): void {
    this.by.set(origin);
    this.count.update((count) => count + 1);
    this.listeners.forEach((listener) => listener(origin));
  }

  /** Calls `listener` on every change until the caller (its service or component) is destroyed. */
  onChange(listener: SchemaChangeListener, destroyRef = inject(DestroyRef)): void {
    this.listeners = [...this.listeners, listener];
    destroyRef.onDestroy(() => {
      this.listeners = this.listeners.filter((other) => other !== listener);
    });
  }
}
