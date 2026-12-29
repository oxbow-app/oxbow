import { Service, inject, signal } from '@angular/core';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { AgentTargetService } from '@mcp/agent-target.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/**
 * Routes the changes agents propose (`propose_changes`) to the table tab they belong to: the tab opens (or is
 * selected) and its `TableSession` reviews them as pending grid edits. A proposal for a connection or database
 * the window is not on waits in `waiting` and is delivered when the window connects to it. Nothing here saves.
 */
@Service()
export class AgentProposalsService {
  private readonly mcp = inject(McpIpcService);
  private readonly target = inject(AgentTargetService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly tables = inject(TableSessionsService);

  private readonly waitingState = signal<readonly ChangeProposal[]>([]);
  /** Proposals for a connection or database other than the window's, oldest first. */
  readonly waiting = this.waitingState.asReadonly();

  constructor() {
    // Without the backend (a plain browser) there is nothing to hear, and the app must still render.
    unlistenOnDestroy(this.mcp.onChangeProposal((proposal) => void this.receive(proposal)));
    this.sessionState.onConnected(() => this.deliverWaiting());
  }

  /** Opens the proposal's table tab and hands it the proposal, or keeps it waiting when it is not for here. */
  async receive(proposal: ChangeProposal): Promise<void> {
    if (!(await this.target.isForThisWindow(proposal))) {
      this.waitingState.update((waiting) => [...waiting, proposal]);
      return;
    }
    const tab = this.tabs.openTable(proposal.table);
    this.tables.get(tab.id)?.propose(proposal);
  }

  dismiss(id: string): void {
    this.waitingState.update((waiting) => waiting.filter((proposal) => proposal.id !== id));
  }

  private async deliverWaiting(): Promise<void> {
    const waiting = this.waitingState();
    this.waitingState.set([]);
    for (const proposal of waiting) {
      await this.receive(proposal);
    }
  }
}
