import { Service, computed, inject, linkedSignal, resource, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { numberedName } from '@queries/numbered-name';
import { REVEAL_SAVED_QUERIES } from '@queries/reveal-saved-queries.token';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { SessionStateService } from '@session/session-state.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';

const NO_FOLDERS: readonly QueryFolder[] = [];
const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/**
 * The folders of the connection's saved queries, one level deep. A new folder is named "New Folder N" and
 * renamed inline at once, like a new query; deleting one leaves its queries loose.
 */
@Service()
export class QueryFoldersService {
  private readonly ipc = inject(SavedQueriesIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly saved = inject(SavedQueriesService);
  private readonly reveal = inject(REVEAL_SAVED_QUERIES);

  private readonly connectionId = computed(() => this.sessionState.connection()?.id ?? null);

  private readonly loaded = resource({
    params: () => this.connectionId() ?? undefined,
    loader: ({ params: connectionId }) => this.ipc.listFolders(connectionId),
  });

  /** The folders in creation order; changed locally after each command. */
  private readonly list = linkedSignal<readonly QueryFolder[]>(() =>
    this.loaded.hasValue() ? (this.loaded.value() ?? NO_FOLDERS) : NO_FOLDERS,
  );

  private readonly failure = signal<string | null>(null);

  /** By name ("Folder 2" before "Folder 10"), whatever order the queries are listed in. */
  readonly folders = computed(() =>
    [...this.list()].sort((a, b) => byName.compare(a.name, b.name)),
  );
  /** What the last command could not do, in a line for the Queries section; null when it worked. */
  readonly error = computed(() => {
    const failure = this.failure();
    if (failure !== null) {
      return failure;
    }
    return this.loaded.error() === undefined
      ? null
      : 'Oxbow couldn’t read the query folders. Try again later.';
  });
  /** The folder whose name is being edited inline in the sidebar. */
  readonly renamingId = signal<string | null>(null);

  /**
   * "New Folder": creates an empty folder named "New Folder N" and starts renaming it. With `queryId` (Move to
   * Folder ▸ New Folder…) the query goes in it first.
   */
  async create(queryId?: string): Promise<void> {
    const name = numberedName(
      'New Folder',
      this.list().map((folder) => folder.name),
    );
    const folder = await this.attempt((connectionId) => this.ipc.createFolder(connectionId, name));
    if (folder === undefined) {
      return;
    }
    this.list.update((all) => [...all, folder]);
    if (queryId !== undefined) {
      await this.saved.move(queryId, folder.id);
    }
    this.startRename(folder.id);
  }

  startRename(id: string): void {
    this.reveal();
    this.renamingId.set(id);
  }

  /** Ends the inline rename: a blank or unchanged name keeps the old one. */
  async rename(id: string, name: string): Promise<void> {
    this.renamingId.set(null);
    const folder = this.list().find((candidate) => candidate.id === id);
    const trimmed = name.trim();
    if (folder === undefined || trimmed === '' || trimmed === folder.name) {
      return;
    }
    const renamed = await this.attempt((connectionId) =>
      this.ipc.renameFolder(connectionId, id, trimmed),
    );
    if (renamed !== undefined) {
      this.replace(renamed);
    }
  }

  cancelRename(): void {
    this.renamingId.set(null);
  }

  /** Folds or unfolds the folder at once, and remembers it. */
  async setCollapsed(id: string, collapsed: boolean): Promise<void> {
    const folder = this.list().find((candidate) => candidate.id === id);
    if (folder === undefined || folder.collapsed === collapsed) {
      return;
    }
    this.replace({ ...folder, collapsed });
    await this.attempt((connectionId) => this.ipc.setFolderCollapsed(connectionId, id, collapsed));
  }

  /** Deletes the folder; its queries stay, loose. */
  async remove(id: string): Promise<boolean> {
    const done = await this.attempt(async (connectionId) => {
      await this.ipc.deleteFolder(connectionId, id);
      return true;
    });
    if (done === undefined) {
      return false;
    }
    this.list.update((all) => all.filter((folder) => folder.id !== id));
    this.saved.release(id);
    return true;
  }

  private replace(folder: QueryFolder): void {
    this.list.update((all) =>
      all.map((candidate) => (candidate.id === folder.id ? folder : candidate)),
    );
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
