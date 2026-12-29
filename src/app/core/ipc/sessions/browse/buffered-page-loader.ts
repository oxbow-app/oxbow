import { invokeCommand } from '@core/ipc/invoke-command';
import { FetchedPage } from '@core/ipc/sessions/browse/fetched-page';
import { LoadedPage } from './page-loader';
import { PageLoader } from '@core/ipc/sessions/browse/page-loader';

/** Pages of an editor query's buffered result: served from Rust memory, never from the database. */
export class BufferedPageLoader implements PageLoader {
  readonly buffered = true;
  private released: Promise<void> | undefined;

  constructor(private readonly resultId: string) {}

  async load(offset: number, pageSize: number): Promise<LoadedPage> {
    const page = await invokeCommand<FetchedPage>('fetch_page', {
      resultId: this.resultId,
      offset,
      pageSize,
    });
    return { rows: page.rows, hasMore: page.hasMore, offset };
  }

  release(): Promise<void> {
    this.released ??= invokeCommand<void>('release_result', { resultId: this.resultId });
    return this.released;
  }
}
