import { Service, computed, inject, resource } from '@angular/core';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionGroup } from '@connections/ipc/connection-group';
import { ConnectionLayout } from '@connections/ipc/connection-layout';
import { ConnectionsIpcService } from '@connections/ipc/connections-ipc.service';
import { ListMove } from '@shared/folder-list/models/list-move';
import { addGroup } from '@connections/groups/add-group';
import { moveGroup } from '@connections/groups/move-group';
import { normalizeLayout } from '@connections/groups/normalize-layout';
import { placeConnection } from '@connections/groups/place-connection';
import { removeGroup } from '@connections/groups/remove-group';

const EMPTY: ConnectionLayout = { order: [], groups: [] };

/**
 * How the connection list is arranged (its top-level order and its groups), loaded from the backend. Every
 * change shows at once and is then saved whole, made whole by `normalizeLayout`; a failed save loads the saved
 * layout again and rejects with an `IpcError`. Until the layout and the connections have loaded, changes do
 * nothing, so a failed load never overwrites the saved layout.
 */
@Service()
export class ConnectionLayoutService {
  private readonly ipc = inject(ConnectionsIpcService);
  private readonly store = inject(ConnectionsStoreService);

  private readonly resource = resource({ loader: () => this.ipc.layout() });

  /** The layout as saved; empty while loading, when it could not load, or when the backend has none. */
  readonly layout = computed<ConnectionLayout>(() =>
    this.resource.hasValue() ? (this.resource.value() ?? EMPTY) : EMPTY,
  );

  /** The groups, in the order they were created. */
  readonly groups = computed<readonly ConnectionGroup[]>(() => this.layout().groups);

  /** Creates a group named `name`, holding `connectionId` when given, and returns it. */
  async create(name: string, connectionId: string | null): Promise<ConnectionGroup | null> {
    const layout = this.editable();
    if (layout === null) {
      return null;
    }
    const group: ConnectionGroup = {
      id: crypto.randomUUID(),
      name,
      collapsed: false,
      connectionIds: [],
    };
    await this.save(addGroup(layout, group, connectionId));
    return group;
  }

  rename(id: string, name: string): Promise<void> {
    return this.update(id, (group) => ({ ...group, name }));
  }

  setCollapsed(id: string, collapsed: boolean): Promise<void> {
    return this.update(id, (group) => ({ ...group, collapsed }));
  }

  /** Deletes the group; its connections stay, at the top level where the group was. */
  async remove(id: string): Promise<void> {
    const layout = this.editable();
    if (layout !== null) {
      await this.save(removeGroup(layout, id));
    }
  }

  /** Puts a connection in a group or at the top level, or moves a group, as dragged or moved by key. */
  async move(move: ListMove): Promise<void> {
    const layout = this.editable();
    if (layout === null) {
      return;
    }
    if (move.kind === 'group') {
      await this.save(moveGroup(layout, move.placement.id, move.placement.to));
      return;
    }
    const { id, groupId, index } = move.placement;
    await this.save(placeConnection(layout, id, groupId, index));
  }

  /** Loads the layout again, after the backend changed it (a duplicate lands after its original). */
  reload(): void {
    this.resource.reload();
  }

  /** The layout made whole, or null until both it and the connections have loaded. */
  private editable(): ConnectionLayout | null {
    if (!this.resource.hasValue() || !this.store.connections.hasValue()) {
      return null;
    }
    return normalizeLayout(this.store.connections.value(), this.layout());
  }

  private async update(
    id: string,
    change: (group: ConnectionGroup) => ConnectionGroup,
  ): Promise<void> {
    const layout = this.editable();
    if (layout === null) {
      return;
    }
    await this.save({
      ...layout,
      groups: layout.groups.map((group) => (group.id === id ? change(group) : group)),
    });
  }

  private async save(layout: ConnectionLayout): Promise<void> {
    this.resource.set(layout);
    try {
      await this.ipc.saveLayout(layout);
    } catch (error) {
      this.resource.reload();
      throw error;
    }
  }
}
