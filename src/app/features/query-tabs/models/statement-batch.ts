import { Cell } from '@core/ipc/common/cell';
import { StatementRequest } from '@editor/models/statement-request';
import { ColumnLayout } from '@results/grid/columns/models/column-layout';

/** How a result tab looked in the previous run, so the one at its position starts the same. */
export type ResultLook = { transposed: boolean; columnLayout: ColumnLayout };

/** The statements of one run, from `from` on, with what they share. */
export type StatementBatch = {
  requests: readonly StatementRequest[];
  /** The values of the query parameters of the run; null when it has none. */
  parameters: Readonly<Record<string, Cell>> | null;
  /** The index of the first statement still to run. */
  from: number;
  /** How the previous run's result tabs looked, by position. */
  layouts: ReadonlyMap<number, ResultLook>;
};
