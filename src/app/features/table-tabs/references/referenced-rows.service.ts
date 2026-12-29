import { Service, inject } from '@angular/core';
import { KeyRow } from '@core/ipc/common/key-row';
import { RowsRequest } from '@results/grid/references/models/row-references';
import { SessionStateService } from '@session/session-state.service';
import { TableRowsIpcService } from '@table-tabs/ipc/table-rows-ipc.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { TabsService } from '@tabs/tabs.service';

/**
 * Opens the rows a grid's foreign key menu asks for: the table's tab (opened, or selected when it is open)
 * filtered by the key. Also reads the one row a key points at, for the grid's peek. The filter is written by the backend for the engine, so it is the same SQL the user
 * could type in the tab's filter field, and stays there to edit or clear. A tab with unsaved edits keeps
 * its view.
 */
@Service()
export class ReferencedRowsService {
  private readonly ipc = inject(TableRowsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly tables = inject(TableSessionsService);

  async open(request: RowsRequest): Promise<void> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null) {
      return;
    }
    const filter = await this.ipc.rowKeyFilter(sessionId, request.key).catch(() => null);
    if (filter === null) {
      return;
    }
    const tab = this.tabs.openTable(request.table);
    this.tables.get(tab.id)?.filterBy(filter);
  }

  /** The row `request` points at; rejects with an `IpcError`, or a plain `Error` without a session. */
  peek(request: RowsRequest): Promise<KeyRow> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null) {
      return Promise.reject(new Error('Not connected'));
    }
    return this.ipc.loadKeyRow(sessionId, request.table, request.key);
  }
}
