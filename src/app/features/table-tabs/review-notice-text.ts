import { ProposalReview } from '@table-tabs/models/proposal-review';
import { agentName } from '@shared/agents/agent-name';
import { countChanges } from '@row-edits/count-changes';

/** What the banner over a table tab says about the proposal it is reviewing. */
export function reviewNoticeText({ proposal, loaded, missing }: ProposalReview): string {
  const agent = agentName(proposal.client);
  const total = proposal.changes.length;
  if (!loaded) {
    return `${agent} proposed ${countChanges(total)}. Loading the rows they touch…`;
  }
  if (missing >= total) {
    return `None of the ${countChanges(total)} ${agent} proposed match a row in the table, so none were added.`;
  }
  const leftOut =
    missing === 0
      ? ''
      : ` ${countChanges(missing)} did not match a row in the table and were left out.`;
  return (
    `Proposed by ${agent}: ${countChanges(total - missing)}, shown as pending edits.${leftOut} ` +
    'Nothing is saved until you click Save.'
  );
}
