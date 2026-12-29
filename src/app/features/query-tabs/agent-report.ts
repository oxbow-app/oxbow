import { EngineKind } from '@core/ipc/common/engine-kind';
import { RunMessage } from '@query-tabs/models/run-message';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';

/** What "Copy for Agent" puts together: the connection, the tab's SQL and the error of its last run. */
export type AgentReportInput = {
  connectionName: string;
  engine: EngineKind;
  database: string | null;
  sql: string;
  messages: readonly RunMessage[];
};

/**
 * The text "Copy for Agent" puts on the clipboard, for the user to paste into an agent's chat: where the SQL
 * runs, the SQL, and the first error of the last run, if it failed. Never rows: only what the user sees in the
 * editor and the Messages tab.
 */
export function agentReport(input: AgentReportInput): string {
  const database = input.database === null ? '' : `, database ${input.database}`;
  const lines = [
    `Oxbow connection ${input.connectionName} (${ENGINE_LABELS[input.engine]}${database}).`,
    '',
    'SQL:',
    '```sql',
    input.sql.trim(),
    '```',
  ];
  const failure = input.messages.find((message) => message.kind === 'failed');
  if (failure?.kind !== 'failed') {
    return lines.join('\n');
  }
  const detail = failure.error.detail === null ? [] : [failure.error.detail];
  return [...lines, '', `Error in ${failure.label}:`, failure.error.title, ...detail].join('\n');
}
