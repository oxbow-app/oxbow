import { Service, inject, signal } from '@angular/core';
import { SessionStateService } from '@session/session-state.service';

/**
 * Which tree rows are open, per session, kept in memory so switching sessions or tabs restores the tree.
 * A session with no entry yet has never been touched and gets the defaults.
 */
@Service()
export class SchemaExpansionService {
  private readonly bySession = signal<ReadonlyMap<string, ReadonlySet<string>>>(new Map());

  constructor() {
    // A closed session's rows are never shown again.
    inject(SessionStateService).onSessionClosed((sessionId) => this.forget(sessionId));
  }

  /** The open ids of the session, or undefined when the user has not opened or closed anything. */
  expandedIds(sessionId: string): ReadonlySet<string> | undefined {
    return this.bySession().get(sessionId);
  }

  set(sessionId: string, ids: ReadonlySet<string>): void {
    this.bySession.update((all) => new Map(all).set(sessionId, ids));
  }

  forget(sessionId: string): void {
    this.bySession.update((all) => {
      const next = new Map(all);
      next.delete(sessionId);
      return next;
    });
  }
}
