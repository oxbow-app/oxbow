import { ColumnLayout } from '@results/grid/columns/models/column-layout';
import { Cell } from '@core/ipc/common/cell';
import { StatementRequest } from '@editor/models/statement-request';

/** One statement to run as part of a run, and how its result tab starts. */
export type StatementRun = {
  /** Its position in the run: "1. SELECT" is index 0. */
  index: number;
  request: StatementRequest;
  /** The values of the query parameters of the run; null when it has none. */
  parameters: Readonly<Record<string, Cell>> | null;
  /**
   * Whether its grid starts transposed: the result tab at the same position in the previous run was, so
   * running a one-row lookup again keeps showing it as a column.
   */
  transposed: boolean;
  /** The hidden and pinned columns of the result tab at the same position in the previous run. */
  columnLayout: ColumnLayout;
  /** The user accepted that the server commits the open transaction before this schema change. */
  allowImplicitCommit: boolean;
};
