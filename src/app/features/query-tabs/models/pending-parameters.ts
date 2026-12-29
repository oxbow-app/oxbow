import { StatementRequest } from '@editor/models/statement-request';

/** Statements the user asked to run that wait for the values of their query parameters. */
export type PendingParameters = {
  requests: readonly StatementRequest[];
  /** The parameters they use, each once, in order. */
  names: readonly string[];
};
