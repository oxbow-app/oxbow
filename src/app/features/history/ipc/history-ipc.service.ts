import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { HistoryEntry } from './history-entry';

/**
 * The query history. The backend records every statement `runStatement` runs; this reads it and deletes from it.
 * Every promise rejects with an `IpcError`.
 */
@Service()
export class HistoryIpcService {
  /**
   * Entries newest first, at most `limit` (the backend caps it at 1,000). `connectionId` keeps one
   * connection's entries; `search` keeps the ones whose SQL contains the text, ignoring case.
   */
  list(options: {
    connectionId?: string;
    search?: string;
    limit: number;
  }): Promise<HistoryEntry[]> {
    return invokeCommand('list_history', {
      connectionId: options.connectionId ?? null,
      search: options.search ?? null,
      limit: options.limit,
    });
  }

  /** Deletes one entry: the newest one equal to `entry`. */
  delete(entry: HistoryEntry): Promise<void> {
    return invokeCommand('delete_history_entry', { entry });
  }

  clear(): Promise<void> {
    return invokeCommand('clear_history');
  }
}
