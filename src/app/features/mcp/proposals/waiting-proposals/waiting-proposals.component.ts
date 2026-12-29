import { Component, computed, inject } from '@angular/core';
import { LucideBot, LucideX } from '@lucide/angular';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { AgentProposalsService } from '@mcp/proposals/agent-proposals.service';
import { waitingProposalText } from '@mcp/proposals/waiting-proposal-text';
import { AgentDraftsService } from '@mcp/drafts/agent-drafts.service';
import { waitingDraftText } from '@mcp/drafts/waiting-draft-text';

/**
 * A floating notice for what agents sent that the window cannot show yet (another connection or database):
 * proposed changes and SQL left for the editor. They open by themselves once the window connects to it.
 */
@Component({
  selector: 'app-waiting-proposals',
  imports: [IconButtonComponent, LucideBot, LucideX],
  templateUrl: './waiting-proposals.component.html',
  styleUrl: './waiting-proposals.component.css',
})
export class WaitingProposalsComponent {
  private readonly proposals = inject(AgentProposalsService);
  private readonly drafts = inject(AgentDraftsService);

  private readonly items = computed(() => [
    ...this.proposals.waiting().map((proposal) => ({
      id: proposal.id,
      text: waitingProposalText(proposal),
      label: 'Dismiss Proposal',
      dismiss: () => this.proposals.dismiss(proposal.id),
    })),
    ...this.drafts.waiting().map((draft) => ({
      id: draft.id,
      text: waitingDraftText(draft),
      label: 'Dismiss SQL',
      dismiss: () => this.drafts.dismiss(draft.id),
    })),
  ]);
}
