import { Service, computed, inject, linkedSignal, resource, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { buildQueryTree } from '@queries/build-query-tree';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { moveInQueryTree } from '@queries/move-in-query-tree';
import { QueryFoldersService } from '@queries/query-folders.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { SessionStateService } from '@session/session-state.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ListMove } from '@shared/folder-list/models/list-move';

const NO_ORDER: readonly string[] = [];

/**
 * The user's own order of the connection's folders and saved queries, and moving them. It applies while the
 * section's sort is Manual; the other sorts leave it as it was, and there a move only changes a query's folder.
 */
@Service()
export class QueryOrderService {
  private readonly ipc = inject(SavedQueriesIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly saved = inject(SavedQueriesService);
  private readonly folders = inject(QueryFoldersService);

  private readonly connectionId = computed(() => this.sessionState.connection()?.id ?? null);

  private readonly loaded = resource({
    params: () => this.connectionId() ?? undefined,
    loader: ({ params: connectionId }) => this.ipc.loadOrder(connectionId),
  });

  private readonly own = linkedSignal<readonly string[]>(() =>
    this.loaded.hasValue() ? (this.loaded.value() ?? NO_ORDER) : NO_ORDER,
  );

  private readonly failure = signal<string | null>(null);
  /** Saves run one after another, so the last order is the one that stays. */
  private writes: Promise<unknown> = Promise.resolve();

  readonly isManual = computed(() => this.saved.sort() === 'manual');
  /** The ids in the user's order, or null while the section is sorted. */
  readonly order = computed(() => (this.isManual() ? this.own() : null));
  /** What the last move could not do, in a line for the Queries section; null when it worked. */
  readonly error = this.failure.asReadonly();

  /** Every folder and query, whatever the search shows. */
  readonly tree = computed(() =>
    buildQueryTree(this.folders.folders(), this.saved.queries(), this.order(), false),
  );

  /** Puts a query or folder where `move` says, at once. Without Manual, only the query's folder changes. */
  async move(move: ListMove): Promise<void> {
    const connectionId = this.connectionId();
    this.failure.set(null);
    const reorder = this.isManual() && connectionId !== null;
    const before = this.own();
    const order = reorder ? moveInQueryTree(this.tree(), move) : before;
    this.own.set(order);
    const moved =
      move.kind === 'item'
        ? this.saved.move(move.placement.id, move.placement.groupId)
        : Promise.resolve();
    if (reorder) {
      try {
        await this.enqueue(() => this.ipc.saveOrder(connectionId, order));
      } catch (error) {
        this.failure.set(describeIpcError(toIpcError(error)).title);
        if (this.own() === order) {
          this.own.set(before);
        }
      }
    }
    await moved;
  }

  /** Move to Folder ▸: the query goes at the end of folder `folderId`. */
  moveInto(queryId: string, folderId: string): Promise<void> {
    return this.move({
      kind: 'item',
      placement: { id: queryId, groupId: folderId, index: Number.MAX_SAFE_INTEGER },
    });
  }

  /** Remove from Folder: the query goes right after folder `folderId`. */
  moveOut(queryId: string, folderId: string): Promise<void> {
    const index = this.tree().findIndex((item) => item.id === folderId) + 1;
    return this.move({ kind: 'item', placement: { id: queryId, groupId: null, index } });
  }

  private enqueue<T>(write: () => Promise<T>): Promise<T> {
    const result = this.writes.then(write);
    this.writes = result.catch(() => undefined);
    return result;
  }
}
