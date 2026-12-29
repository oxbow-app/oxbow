import { Signal } from '@angular/core';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { TableRowsIpcService } from '@table-tabs/ipc/table-rows-ipc.service';

/** What a table tab's row counter needs from its tab. */
export type TableRowCounterContext = {
  ipc: Pick<TableRowsIpcService, 'countRows' | 'cancelRowCount'>;
  /** The backend session to count on; null once the window disconnected. */
  sessionId(): string | null;
  /** The tab's sort and filter; the count follows the filter. */
  view: Signal<TableView>;
  /** A new id for each count, unique across windows. */
  newCountId(): string;
};
