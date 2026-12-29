import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { agentName } from '@shared/agents/agent-name';
import { countChanges } from '@row-edits/count-changes';

/**
 * What the notice over a table tab says about the next waiting proposal: `locked` while the grid holds the
 * user's own unsaved edits, `reviewing` while another proposal is shown.
 */
export function queuedNoticeText(
  next: ChangeProposal,
  waiting: number,
  state: { locked: boolean; reviewing: boolean },
): string {
  const more = waiting > 1 ? ` (${waiting} proposals waiting)` : '';
  const head = `${agentName(next.client)} proposed ${countChanges(next.changes.length)} to this table${more}.`;
  if (state.reviewing) {
    return `${head} Finish this review to see them.`;
  }
  if (state.locked) {
    return `${head} Save or discard your edits to review them; they are kept apart until then.`;
  }
  return `${head} Review them as pending edits.`;
}
