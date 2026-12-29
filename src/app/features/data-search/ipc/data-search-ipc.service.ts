import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { SearchEvent } from './search-event';
import { SearchRequest } from './search-request';
import { SearchSummary } from './search-summary';

/** Search Data. Every promise rejects with an `IpcError`. */
@Service()
export class DataSearchIpcService {
  /**
   * Searches the request's tables one by one, on a connection of its own opened like `sessionId`'s.
   * `onEvent` hears each table as it is searched and each match; `stop` with the same `searchId` ends it,
   * and it resolves with `stopped`.
   */
  search(
    sessionId: string,
    searchId: string,
    request: SearchRequest,
    onEvent: (event: SearchEvent) => void,
  ): Promise<SearchSummary> {
    const channel = new Channel<SearchEvent>();
    channel.onmessage = onEvent;
    return invokeCommand('search_data', { sessionId, searchId, request, onEvent: channel });
  }

  /** Stops the search started with `searchId`, if it still runs. */
  stop(searchId: string): Promise<void> {
    return invokeCommand('stop_data_search', { searchId });
  }
}
