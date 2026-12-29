import { describeSummary } from '@shared/agents/describe-summary';
import { agentName } from '@shared/agents/agent-name';
import { AgentSqlOrigin } from '@tabs/models/agent-sql-origin';

/** What the notice on a tab with an agent's SQL says: whose it is, what it does, and that nothing ran. */
export function draftNoticeText(origin: AgentSqlOrigin): string {
  const { summary } = origin;
  const changes = summary.writes > 0 || summary.schemaChanges > 0 || summary.other > 0;
  const advice = changes
    ? 'Nothing ran. Read it before you run it: it runs with this connection’s own user.'
    : 'Nothing ran.';
  return `${agentName(origin.client)} left this SQL here (${describeSummary(summary)}). ${advice}`;
}
