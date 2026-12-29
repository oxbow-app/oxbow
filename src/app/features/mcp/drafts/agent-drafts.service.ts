import { Service, inject, signal } from '@angular/core';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { QueryDraft } from '@mcp/ipc/query-draft';
import { AgentTargetService } from '@mcp/agent-target.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { SessionStateService } from '@session/session-state.service';
import { agentName } from '@shared/agents/agent-name';
import { TabsService } from '@tabs/tabs.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/**
 * Opens the SQL agents leave (`open_query`) in a new editor tab, behind the one the user is on. SQL for a
 * connection or database the window is not on waits in `waiting` and opens when the window connects to it.
 * Nothing here runs or saves it.
 */
@Service()
export class AgentDraftsService {
  private readonly mcp = inject(McpIpcService);
  private readonly target = inject(AgentTargetService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly sessions = inject(QuerySessionsService);

  private readonly waitingState = signal<readonly QueryDraft[]>([]);
  /** SQL for a connection or database other than the window's, oldest first. */
  readonly waiting = this.waitingState.asReadonly();

  constructor() {
    // Without the backend (a plain browser) there is nothing to hear, and the app must still render.
    unlistenOnDestroy(this.mcp.onQueryDraft((draft) => void this.receive(draft)));
    this.sessionState.onConnected(() => this.deliverWaiting());
  }

  /** Opens the SQL in a new tab, or keeps it waiting when it is not for here. */
  async receive(draft: QueryDraft): Promise<void> {
    if (!(await this.target.isForThisWindow(draft))) {
      this.waitingState.update((waiting) => [...waiting, draft]);
      return;
    }
    const tab = this.tabs.openAgentQuery(
      draft.id,
      draft.title ?? `From ${agentName(draft.client)}`,
      {
        client: draft.client,
        title: draft.title,
        summary: draft.summary,
        sql: draft.sql,
      },
    );
    this.sessions.get(tab.id)?.script.set(draft.sql);
  }

  dismiss(id: string): void {
    this.waitingState.update((waiting) => waiting.filter((draft) => draft.id !== id));
  }

  private async deliverWaiting(): Promise<void> {
    const waiting = this.waitingState();
    this.waitingState.set([]);
    for (const draft of waiting) {
      await this.receive(draft);
    }
  }
}
