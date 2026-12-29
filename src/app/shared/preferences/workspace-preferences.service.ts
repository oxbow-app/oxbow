import { Service } from '@angular/core';
import { DEFAULT_PAGE_SIZE } from '@core/ipc/sessions/browse/default-page-size';
import { PAGE_SIZE_OPTIONS } from '@shared/preferences/page-size-options';
import { StoredPreference } from './stored-preference';
import { storedNumber } from './stored-number';

/**
 * How the workspace starts, chosen in Settings > General: the rows per page of a new result or table, and whether
 * Oxbow opens the connection of last time when it starts.
 */
@Service()
export class WorkspacePreferencesService {
  private readonly pageSizePreference = new StoredPreference(
    'oxbow.pageSize',
    storedNumber(PAGE_SIZE_OPTIONS, DEFAULT_PAGE_SIZE),
  );
  private readonly reopenPreference = new StoredPreference(
    'oxbow.reopenLastConnection',
    (stored) => stored !== 'false',
  );

  private readonly beginOnReadsPreference = new StoredPreference(
    'oxbow.beginOnReads',
    (stored) => stored === 'true',
  );

  /**
   * In manual commit mode, whether every statement opens the transaction, plain reads included, as most SQL
   * clients do. Off by default: only a statement that may change something opens it.
   */
  readonly beginOnReads = this.beginOnReadsPreference.value;
  /** The first page's size of every result and table; the pager still changes it for one of them. */
  readonly pageSize = this.pageSizePreference.value;
  /** On by default. */
  readonly reopenLastConnection = this.reopenPreference.value;

  setPageSize(size: number): void {
    this.pageSizePreference.set(size);
  }

  setBeginOnReads(beginOnReads: boolean): void {
    this.beginOnReadsPreference.set(beginOnReads);
  }

  setReopenLastConnection(reopen: boolean): void {
    this.reopenPreference.set(reopen);
  }
}
