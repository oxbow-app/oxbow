import { TableView } from '@core/ipc/sessions/browse/table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';

/** The run a table tab's grid shows, and the sort and filter it was queried with. */
export type ShownRun = {
  run: QueryRun;
  view: TableView;
};
