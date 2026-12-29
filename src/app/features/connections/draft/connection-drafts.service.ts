import { Service, computed, signal } from '@angular/core';
import { ConnectionDraft } from '@connections/models/connection-draft';

/**
 * Unsaved edits to connection forms, by connection id (`NEW_CONNECTION_ID` for one not saved yet), so switching
 * connections keeps them and coming back resumes the form. In memory only, for as long as the app is open: a
 * draft can hold a password, which is only ever written to the Keychain.
 */
@Service()
export class ConnectionDraftsService {
  private readonly byId = signal<ReadonlyMap<string, ConnectionDraft>>(new Map());

  /** The ids with an unsaved draft; the same set while only the drafts' contents change. */
  readonly ids = computed(() => new Set(this.byId().keys()), {
    equal: (a, b) => a.size === b.size && [...a].every((id) => b.has(id)),
  });

  get(id: string): ConnectionDraft | undefined {
    return this.byId().get(id);
  }

  set(id: string, draft: ConnectionDraft): void {
    if (this.byId().get(id) === draft) {
      return;
    }
    this.byId.update((drafts) => new Map(drafts).set(id, draft));
  }

  delete(id: string): void {
    if (!this.byId().has(id)) {
      return;
    }
    this.byId.update((drafts) => {
      const next = new Map(drafts);
      next.delete(id);
      return next;
    });
  }
}
