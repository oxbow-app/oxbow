import { Service, inject } from '@angular/core';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SessionStateService } from '@session/session-state.service';

/** The connection and database an agent worked on, as its proposals and drafts carry them. */
export type AgentTarget = {
  readonly connectionId: string;
  readonly database: string | null;
};

/**
 * Whether what an agent sent is for the window as it is now: the same connection and database. Applying it on
 * another database would touch a table the agent never looked at.
 */
@Service()
export class AgentTargetService {
  private readonly sessions = inject(SessionsIpcService);
  private readonly sessionState = inject(SessionStateService);

  async isForThisWindow(target: AgentTarget): Promise<boolean> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null || this.sessionState.connection()?.id !== target.connectionId) {
      return false;
    }
    if (target.database === null) {
      return true;
    }
    try {
      const databases = await this.sessions.listDatabases(sessionId);
      // The window may have moved while the databases were listed: that answer is about the old session, so
      // ask again about the one it is on now.
      if (this.sessionState.sessionId() !== sessionId) {
        return this.isForThisWindow(target);
      }
      return databases.find((database) => database.isCurrent)?.name === target.database;
    } catch {
      return false;
    }
  }
}
