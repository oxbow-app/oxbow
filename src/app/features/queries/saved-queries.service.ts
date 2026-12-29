import { Service, computed, inject, linkedSignal, resource, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { SavedQuery } from '@queries/ipc/saved-query';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { copyName } from '@queries/copy-name';
import { QuerySort } from '@queries/models/query-sort';
import { readQuerySort, writeQuerySort } from '@queries/query-sort-storage';
import { sortQueries } from '@queries/sort-queries';
import { untitledName } from '@queries/untitled-name';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { REVEAL_SAVED_QUERIES } from '@queries/reveal-saved-queries.token';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';

const NO_QUERIES: readonly SavedQuery[] = [];

/**
 * The connection's saved queries and the tabs that show them. Every query is saved from the moment it is
 * created ("Untitled Query N"); a tab is the open document of one saved query, and `QueryAutosaveService`
 * writes its script back as it is edited.
 */
@Service()
export class SavedQueriesService {
  private readonly ipc = inject(SavedQueriesIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly scripts = inject(QUERY_SCRIPTS);
  private readonly reveal = inject(REVEAL_SAVED_QUERIES);

  private readonly connectionId = computed(() => this.sessionState.connection()?.id ?? null);

  private readonly loaded = resource({
    params: () => this.connectionId() ?? undefined,
    loader: ({ params: connectionId }) => this.ipc.list(connectionId),
  });

  /** The saved queries, in the order they were first saved; changed locally after each command. */
  private readonly list = linkedSignal<readonly SavedQuery[]>(() =>
    this.loaded.hasValue() ? (this.loaded.value() ?? NO_QUERIES) : NO_QUERIES,
  );

  private readonly failure = signal<string | null>(null);
  /** Writes of one query run one after another, so a slow save never lands after a rename. */
  private writes: Promise<unknown> = Promise.resolve();

  /** How the sidebar lists the queries, remembered per connection. */
  readonly sort = linkedSignal<QuerySort>(() => readQuerySort(this.connectionId()));
  /** Sorted as `sort` asks; newest first in the user's own order, which the sidebar's list then applies. */
  readonly queries = computed(() => sortQueries(this.list(), this.sort()));
  readonly isLoading = computed(() => this.loaded.isLoading());
  /** What the last command could not do, in a line for the Queries section; null when it worked. */
  readonly error = computed(() => {
    const failure = this.failure();
    if (failure !== null) {
      return failure;
    }
    const error = this.loaded.error();
    return error === undefined ? null : 'Oxbow couldn’t read the saved queries. Try again later.';
  });
  /** The query whose name is being edited inline in the sidebar. */
  readonly renamingId = signal<string | null>(null);

  /** The query of the active tab, for the sidebar's selection. */
  readonly activeQueryId = computed(() => {
    const tab = this.tabs.active();
    return tab?.kind === 'query' ? tab.queryId : null;
  });

  /** Selects the tab already showing `query`, or opens a query tab with its SQL. */
  open(query: SavedQuery): void {
    const tabId = this.tabs.queryTabOf(query.id);
    if (tabId !== undefined) {
      this.tabs.select(tabId);
      return;
    }
    const tab = this.tabs.openQuery(query);
    this.scripts.scriptOf(tab.id)?.set(query.sql);
  }

  /** "Duplicate": saves a copy named "<name> copy" in the same folder and starts renaming it in the sidebar. */
  async duplicate(id: string): Promise<void> {
    const query = this.find(id);
    if (query === undefined) {
      return;
    }
    const saved = await this.enqueue(async () => {
      const name = copyName(
        query.name,
        this.list().map((other) => other.name),
      );
      const created = await this.attempt((connectionId) =>
        this.ipc.save({ connectionId, name, sql: query.sql, folderId: query.folderId }),
      );
      if (created !== undefined) {
        this.list.update((all) => [...all, created]);
      }
      return created;
    });
    if (saved !== undefined) {
      this.startRename(saved.id);
    }
  }

  /** "Copy SQL": puts the saved SQL (not edits the autosave has yet to write) on the clipboard. */
  async copySql(id: string): Promise<void> {
    const query = this.find(id);
    if (query === undefined) {
      return;
    }
    try {
      await navigator.clipboard.writeText(query.sql);
    } catch {
      this.failure.set('Oxbow couldn’t copy the SQL to the clipboard.');
    }
  }

  /**
   * Saves a new query named "Untitled Query N" (with `sql`, empty by default; in `folderId`, loose by default)
   * and opens it in a tab at once. Only `rename` starts the inline rename in the sidebar (its "+" and a folder's
   * New Query); the other entry points leave the focus in the editor.
   */
  async create(
    options: { sql?: string; rename?: boolean; folderId?: string | null } = {},
  ): Promise<void> {
    const sql = options.sql ?? '';
    const folderId = options.folderId ?? null;
    // Queued so two quick creations see each other's names.
    const saved = await this.enqueue(async () => {
      const name = this.nextName();
      const created = await this.attempt((connectionId) =>
        this.ipc.save({ connectionId, name, sql, folderId }),
      );
      if (created !== undefined) {
        this.list.update((all) => [...all, created]);
      }
      return created;
    });
    if (saved === undefined) {
      return;
    }
    this.open(saved);
    if (options.rename === true) {
      this.startRename(saved.id);
    }
  }

  /**
   * Saves the script of the agent's tab `tabId` as a new query, named `name` or "Untitled Query N", and makes the
   * tab show it. The user edited the agent's SQL, so it is now theirs to keep. Resolves with a line describing
   * what failed, or null when it is saved. Never throws.
   */
  async saveAgentQuery(tabId: string, name: string | null, sql: string): Promise<string | null> {
    this.failure.set(null);
    const saved = await this.enqueue(() =>
      this.attempt((connectionId) =>
        this.ipc.save({ connectionId, name: name ?? this.nextName(), sql }),
      ),
    );
    if (saved === undefined) {
      return this.failure() ?? 'Oxbow couldn’t save this query.';
    }
    this.list.update((all) => [...all, saved]);
    this.tabs.adopt(tabId, saved);
    return null;
  }

  /**
   * Writes the script `readSql` returns back to the query, unless it is already what was saved. Resolves with
   * a line describing what failed, or null when it is saved (or the query is gone). Never throws.
   */
  saveScript(queryId: string, readSql: () => string): Promise<string | null> {
    return this.enqueue(async () => {
      const connectionId = this.connectionId();
      const query = this.find(queryId);
      const sql = readSql();
      if (connectionId === null || query === undefined || query.sql === sql) {
        return null;
      }
      try {
        const saved = await this.ipc.save({ connectionId, id: query.id, name: query.name, sql });
        this.replace(saved);
        return null;
      } catch (error) {
        return describeIpcError(toIpcError(error)).title;
      }
    });
  }

  setSort(sort: QuerySort): void {
    this.sort.set(sort);
    const connectionId = this.connectionId();
    if (connectionId !== null) {
      writeQuerySort(connectionId, sort);
    }
  }

  startRename(id: string): void {
    this.reveal();
    this.renamingId.set(id);
  }

  /** Ends the inline rename: a blank or unchanged name keeps the old one. */
  async rename(id: string, name: string): Promise<void> {
    this.renamingId.set(null);
    const query = this.find(id);
    const trimmed = name.trim();
    if (query === undefined || trimmed === '' || trimmed === query.name) {
      return;
    }
    const renamed = await this.enqueue(() =>
      this.attempt((connectionId) => this.ipc.rename(connectionId, id, trimmed)),
    );
    if (renamed === undefined) {
      return;
    }
    this.replace(renamed);
    const tabId = this.tabs.queryTabOf(id);
    if (tabId !== undefined) {
      this.tabs.retitle(tabId, renamed.name);
    }
  }

  cancelRename(): void {
    this.renamingId.set(null);
  }

  /** Puts the query in folder `folderId` at once, or leaves it loose with null; back if it can't be saved. */
  async move(id: string, folderId: string | null): Promise<void> {
    const query = this.find(id);
    if (query === undefined || query.folderId === folderId) {
      return;
    }
    this.setFolder(id, folderId);
    const moved = await this.enqueue(() =>
      this.attempt((connectionId) => this.ipc.move(connectionId, id, folderId)),
    );
    if (moved === undefined) {
      this.setFolder(id, query.folderId);
    }
  }

  /** After folder `folderId` was deleted: its queries are loose, as the backend left them. */
  release(folderId: string): void {
    this.list.update((all) =>
      all.map((query) => (query.folderId === folderId ? { ...query, folderId: null } : query)),
    );
  }

  /** Deletes the query and closes the tab showing it. */
  async remove(id: string): Promise<boolean> {
    const done = await this.attempt(async (connectionId) => {
      await this.ipc.delete(connectionId, id);
      return true;
    });
    if (done === undefined) {
      return false;
    }
    this.list.update((all) => all.filter((query) => query.id !== id));
    const tabId = this.tabs.queryTabOf(id);
    if (tabId !== undefined) {
      this.tabs.close(tabId);
    }
    return true;
  }

  private nextName(): string {
    return untitledName(this.list().map((query) => query.name));
  }

  private find(id: string): SavedQuery | undefined {
    return this.list().find((query) => query.id === id);
  }

  private setFolder(id: string, folderId: string | null): void {
    this.list.update((all) =>
      all.map((query) => (query.id === id ? { ...query, folderId } : query)),
    );
  }

  private replace(saved: SavedQuery): void {
    this.list.update((all) => all.map((query) => (query.id === saved.id ? saved : query)));
  }

  private enqueue<T>(write: () => Promise<T>): Promise<T> {
    const result = this.writes.then(write);
    this.writes = result.catch(() => undefined);
    return result;
  }

  /** Runs a command for the current connection; a failure is kept in `error` and resolves undefined. */
  private async attempt<T>(command: (connectionId: string) => Promise<T>): Promise<T | undefined> {
    const connectionId = this.connectionId();
    if (connectionId === null) {
      return undefined;
    }
    this.failure.set(null);
    try {
      return await command(connectionId);
    } catch (error) {
      this.failure.set(describeIpcError(toIpcError(error)).title);
      return undefined;
    }
  }
}
