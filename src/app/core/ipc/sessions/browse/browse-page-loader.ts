import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { BrowseResult } from '@core/ipc/sessions/browse/browse-result';
import { KeysetCursor } from '@core/ipc/sessions/browse/keyset-cursor';
import { LoadedPage } from './page-loader';
import { PageLoader } from '@core/ipc/sessions/browse/page-loader';
import { QueryEvent } from '@core/ipc/sessions/run/query-run-start';
import { Row } from '@core/ipc/common/row';
import { TableView } from '@core/ipc/sessions/browse/table-view';

/** The page last read and its order keys, which the page next to it is read from. */
type ShownPage = Pick<BrowseResult, 'offset' | 'pageSize' | 'firstKey' | 'lastKey'>;

/**
 * Pages of a table browse: each page is its own query, filtered and sorted by the tab's view (the primary key
 * breaks ties). The page right after or right before the one last read is read from that page's order key, so
 * it is as fast deep in a big table as at the start. With an exact row count the last page is read from the end of
 * the order, just as fast; without one the last page is not offered. Any other page uses an OFFSET. The backend falls back to the OFFSET itself when the view cannot be
 * paged by key. Nothing is buffered on the backend, so there is nothing to release.
 */
export class BrowsePageLoader implements PageLoader {
  readonly buffered = false;
  private shown: ShownPage | null = null;

  constructor(
    private readonly sessionId: string,
    private readonly schema: string,
    private readonly table: string,
    private readonly view: TableView,
  ) {}

  async load(offset: number, pageSize: number, totalRows?: number): Promise<LoadedPage> {
    const rows: Row[] = [];
    let notify = (): void => undefined;
    const channel = new Channel<QueryEvent>();
    channel.onmessage = (event) => {
      if (event.kind === 'rows') {
        rows.push(...event.rows);
        notify();
      }
    };
    const result = await this.run(channel, offset, pageSize, totalRows);
    // Channel messages can still be on their way when the command resolves.
    while (rows.length < result.rowsReturned) {
      await new Promise<void>((resolve) => (notify = resolve));
    }
    return { rows, hasMore: result.hasMore, offset: result.offset };
  }

  /** Runs the page query, streaming its rows to `channel`, and keeps the page's keys for the next one. */
  async run(
    channel: Channel<QueryEvent>,
    offset: number,
    pageSize: number,
    totalRows?: number,
  ): Promise<BrowseResult> {
    const result = await invokeCommand<BrowseResult>('browse_table', {
      sessionId: this.sessionId,
      schema: this.schema,
      table: this.table,
      view: this.view,
      offset,
      pageSize,
      cursor:
        this.adjacentCursor(offset, pageSize) ?? this.lastPageCursor(offset, pageSize, totalRows),
      onEvent: channel,
    });
    this.shown = result;
    return result;
  }

  release(): Promise<void> {
    return Promise.resolve();
  }

  /** The key to read the page at `offset` from: when it is right after or right before the page last read. */
  private adjacentCursor(offset: number, pageSize: number): KeysetCursor | null {
    const shown = this.shown;
    if (shown === null || shown.pageSize !== pageSize) {
      return null;
    }
    if (offset === shown.offset + pageSize && shown.lastKey !== null) {
      return { kind: 'after', key: shown.lastKey };
    }
    if (offset === shown.offset - pageSize && shown.firstKey !== null) {
      return { kind: 'before', key: shown.firstKey };
    }
    return null;
  }

  /**
   * The cursor for the last page when `offset` starts it in `totalRows` rows: as many rows as an OFFSET page
   * there would hold. Null for any other page, for the first (an OFFSET of 0 costs nothing), and without a count.
   */
  private lastPageCursor(
    offset: number,
    pageSize: number,
    totalRows: number | undefined,
  ): KeysetCursor | null {
    if (
      totalRows === undefined ||
      offset <= 0 ||
      offset >= totalRows ||
      offset + pageSize < totalRows
    ) {
      return null;
    }
    return { kind: 'last', rows: totalRows - offset };
  }
}
