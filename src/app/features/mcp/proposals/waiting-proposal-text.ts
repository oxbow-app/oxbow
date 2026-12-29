import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { agentName } from '@shared/agents/agent-name';
import { countChanges } from '@row-edits/count-changes';

/** What the floating notice says about a proposal for a connection or database the window is not on. */
export function waitingProposalText(proposal: ChangeProposal): string {
  const table = [proposal.table.schema, proposal.table.table]
    .filter((part) => part !== null)
    .join('.');
  const where =
    proposal.database === null
      ? proposal.connectionName
      : `${proposal.connectionName} (database ${proposal.database})`;
  return (
    `${agentName(proposal.client)} proposed ${countChanges(proposal.changes.length)} to ${table} on ` +
    `${where}. Open it to review them.`
  );
}
