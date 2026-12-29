import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { QueryPlan } from './query-plan';

/** Statement plans. Every promise rejects with an `IpcError`. */
@Service()
export class PlanIpcService {
  /**
   * The plan of one statement. Without `analyze` nothing runs. With it the statement runs and the plan
   * carries real rows and times; the backend refuses that (`explainRefused`) for anything but a read.
   * `defaultSchema` is where the statement's unqualified tables live, to size the ones it scans in full.
   * `SessionsIpcService.cancel` stops a plan that is running its statement.
   */
  explain(
    sessionId: string,
    sql: string,
    analyze: boolean,
    defaultSchema: string | null,
  ): Promise<QueryPlan> {
    return invokeCommand('explain_statement', { sessionId, sql, analyze, defaultSchema });
  }
}
