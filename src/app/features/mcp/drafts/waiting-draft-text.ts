import { describeSummary } from '@shared/agents/describe-summary';
import { QueryDraft } from '@mcp/ipc/query-draft';
import { agentName } from '@shared/agents/agent-name';

/** What the floating notice says about SQL for a connection or database the window is not on. */
export function waitingDraftText(draft: QueryDraft): string {
  const where =
    draft.database === null
      ? draft.connectionName
      : `${draft.connectionName} (database ${draft.database})`;
  return (
    `${agentName(draft.client)} left SQL for ${where} (${describeSummary(draft.summary)}). ` +
    'Open it to read it.'
  );
}
