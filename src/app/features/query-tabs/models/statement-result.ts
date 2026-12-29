import { ColumnLayout } from '@results/grid/columns/models/column-layout';
import { Signal, WritableSignal } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { StatementRequest } from '@editor/models/statement-request';
import { Cell } from '@core/ipc/common/cell';
import { ErrorDescription } from '@shared/errors/error-description';

/** One statement of a run and its result: a result tab inside the query tab, labelled "1. SELECT". */
export type StatementResult = {
  id: string;
  /** Its position in the run: "1. SELECT" is index 0. Closing another tab does not change it. */
  index: number;
  label: string;
  request: StatementRequest;
  /** The values its query parameters ran with, to run it again the same way; null without parameters. */
  parameters: Readonly<Record<string, Cell>> | null;
  run: QueryRun;
  /** Whether the grid shows this result transposed (records as columns); kept while the query tab is open. */
  transposed: WritableSignal<boolean>;
  /** The grid's hidden and pinned columns; carried to the result at the same position when run again. */
  columnLayout: WritableSignal<ColumnLayout>;
  /**
   * Whether the result's grid holds edits not saved to the database, bound by the result's view once its grid
   * exists (as a table tab binds `locked`). Running again or closing the result asks first while it is true.
   */
  unsavedEdits: WritableSignal<Signal<boolean>>;
  /** While the grid's edits to this result are being saved. */
  saving: WritableSignal<boolean>;
  /** Why the last save failed; the grid keeps the edits. */
  saveError: WritableSignal<ErrorDescription | null>;
};
