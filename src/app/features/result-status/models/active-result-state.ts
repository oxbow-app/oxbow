import { WritableSignal } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { TableRowCounter } from '@table-tabs/table-row-counter';

/** The result the status bar describes: the active tab's visible run, and whether its page is held. */
export type ActiveResultState = {
  run: QueryRun;
  /** The grid has unsaved edits, so the page controls are disabled. */
  locked: boolean;
  /** Whether its grid is transposed; the View menu's Transpose toggles it. */
  transposed: WritableSignal<boolean>;
  /** A table tab's row count, which numbers its pages; null for an editor result. */
  rowCount: TableRowCounter | null;
};
