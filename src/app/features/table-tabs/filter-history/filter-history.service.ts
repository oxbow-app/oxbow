import { Service, inject, signal } from '@angular/core';
import { TableRef } from '@core/ipc/common/table-ref';
import { SessionStateService } from '@session/session-state.service';

/** How many filters each table remembers. */
export const MAX_RECENT_FILTERS = 10;

const KEY_PREFIX = 'oxbow.filterHistory';

/**
 * The filters recently run on each table, most recent first, kept in `localStorage` per connection, schema and
 * table. Only filters that ran without error are remembered; running one again moves it to the top, and
 * the user can remove one from the list. Without
 * storage, or without a connection, nothing is remembered.
 */
@Service()
export class FilterHistoryService {
  private readonly sessionState = inject(SessionStateService);
  /** Bumped on every change, so readers of `recent` run again. */
  private readonly changes = signal(0);

  /** The table's recent filters, most recent first; read from storage each time, so other windows' show up. */
  recent(table: TableRef): readonly string[] {
    this.changes();
    const key = this.keyFor(table);
    return key === null ? [] : readFilters(key);
  }

  /** Puts `filter` at the top of the table's list, dropping an equal one and anything past the limit. */
  remember(table: TableRef, filter: string): void {
    const key = this.keyFor(table);
    const condition = filter.trim();
    if (key === null || condition === '') {
      return;
    }
    const next = [condition, ...readFilters(key).filter((other) => other !== condition)].slice(
      0,
      MAX_RECENT_FILTERS,
    );
    this.store(key, next);
  }

  /** Removes `filter` from the table's list. */
  forget(table: TableRef, filter: string): void {
    const key = this.keyFor(table);
    if (key === null) {
      return;
    }
    this.store(
      key,
      readFilters(key).filter((other) => other !== filter),
    );
  }

  private store(key: string, filters: readonly string[]): void {
    try {
      localStorage.setItem(key, JSON.stringify(filters));
    } catch {
      return;
    }
    this.changes.update((count) => count + 1);
  }

  private keyFor(table: TableRef): string | null {
    const connection = this.sessionState.connection();
    if (connection === null) {
      return null;
    }
    return `${KEY_PREFIX}.${JSON.stringify([connection.id, table.schema, table.table])}`;
  }
}

function readFilters(key: string): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
    if (!Array.isArray(stored)) {
      return [];
    }
    return stored
      .filter((item): item is string => typeof item === 'string')
      .slice(0, MAX_RECENT_FILTERS);
  } catch {
    return [];
  }
}
