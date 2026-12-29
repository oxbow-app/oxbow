import { StatementRequest } from '@editor/models/statement-request';
import { QueryPlan } from '@query-plan/ipc/query-plan';
import { ErrorDescription } from '@shared/errors/error-description';

/** The Plan tab of a query tab: the plan asked for last, or how asking for it went. */
export type PlanResult = {
  /** The statement the plan is of. */
  request: StatementRequest;
  /** Asked with run times (Explain Analyze), which runs the statement. */
  analyze: boolean;
  status: 'running' | 'succeeded' | 'failed' | 'cancelled';
  /** Set once it succeeded. */
  plan: QueryPlan | null;
  /** Set once it failed. */
  error: ErrorDescription | null;
};
