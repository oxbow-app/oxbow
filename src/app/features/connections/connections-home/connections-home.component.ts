import { Component, computed, inject, linkedSignal, signal, viewChild } from '@angular/core';
import { CdkScrollable } from '@angular/cdk/scrolling';
import { LucideFolderPlus, LucideImport, LucidePlus, LucideTrash2 } from '@lucide/angular';
import { ConnectionListComponent } from '@connections/connection-list/connection-list.component';
import { ConnectionFormComponent } from '@connections/connection-form/connection-form.component';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionDraftsService } from '@connections/draft/connection-drafts.service';
import { HostKeyPromptComponent } from '@connections/host-key-prompt/host-key-prompt.component';
import { UnknownHostKey } from '@connections/models/unknown-host-key';
import { NEW_CONNECTION_ID } from '@connections/new-connection-id';
import { keepSelection } from '@connections/keep-selection';
import { HomeSheet } from '@connections/models/home-sheet';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { matchesShortcut } from '@shared/platform/matches-shortcut';
import { secretStoreCopy } from '@shared/errors/secret-store-copy';
import { PLATFORM } from '@shared/platform/platform.token';
import { AppMenuButtonComponent } from '@app-menu/app-menu-button/app-menu-button.component';
import { WindowControlsComponent } from '@shared/window-chrome/window-controls/window-controls.component';
import { CONNECTION_OPENER } from '@connections/connection-opener.token';
import { ConnectionLayoutService } from '@connections/groups/connection-layout.service';
import { buildConnectionTree } from '@connections/groups/build-connection-tree';
import { GroupSheetComponent } from '@connections/groups/group-sheet/group-sheet.component';
import { GroupSheet } from '@connections/groups/models/group-sheet';
import { ListMove } from '@shared/folder-list/models/list-move';
import { stepMove } from '@connections/groups/step-move';
import { LayoutEntry } from '@connections/ipc/connection-layout';
import { connectionContextMenu } from '@connections/menus/connection-context-menu';
import { groupContextMenu } from '@connections/menus/group-context-menu';
import { MenuRequest } from '@connections/models/menu-request';
import { ConnectionGroup } from '@connections/ipc/connection-group';
import { SearchFieldComponent } from '@shared/search-field/search-field.component';
import { noMatchesText } from '@shared/outline/no-matches-text';
import { ImportConnectionsSheetComponent } from '@connections/import/import-connections-sheet/import-connections-sheet.component';

/**
 * The window before connecting, as a split view: the saved connections on the left (search, groups, New Connection,
 * New Folder, Import Connections, delete) and the form of the selected one on the right (Test, Save, Connect); New Connection adds an
 * unsaved entry to the list and shows an empty form. Deleting asks in a sheet. Connecting hands over to the window
 * shell. On Windows and Linux the title strip holds the ≡ menu button and the window's buttons.
 */
@Component({
  selector: 'app-connections-home',
  imports: [
    ConnectionListComponent,
    ConnectionFormComponent,
    ConfirmSheetComponent,
    ButtonComponent,
    IconButtonComponent,
    ErrorMessageComponent,
    HostKeyPromptComponent,
    CdkScrollable,
    LucideFolderPlus,
    LucideImport,
    LucidePlus,
    LucideTrash2,
    GroupSheetComponent,
    ImportConnectionsSheetComponent,
    SearchFieldComponent,
    AppMenuButtonComponent,
    WindowControlsComponent,
  ],
  templateUrl: './connections-home.component.html',
  styleUrl: './connections-home.component.css',
  host: { '(document:keydown)': 'findFromKeyboard($event)' },
})
export class ConnectionsHomeComponent {
  private readonly store = inject(ConnectionsStoreService);
  private readonly opener = inject(CONNECTION_OPENER);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly drafts = inject(ConnectionDraftsService);
  private readonly platform = inject(PLATFORM);
  private readonly layout = inject(ConnectionLayoutService);

  /** Windows and Linux: the ≡ menu button and the window's buttons in the title strip, where macOS has traffic lights. */
  private readonly windowChrome = this.platform !== 'macos';
  /** Where the delete sheet says the password is removed from. */
  private readonly secretStore = secretStoreCopy(this.platform).removedFrom;
  /** ⌘⌫ on macOS, Delete on Windows and Linux, as each system's file managers do. */
  private readonly deleteShortcut = this.platform === 'macos' ? 'Mod+Backspace' : 'Delete';

  private readonly connections = computed<readonly ConnectionConfig[]>(() =>
    this.store.connections.hasValue() ? this.store.connections.value() : [],
  );
  /** The search text of the list. */
  private readonly query = signal('');
  private readonly tree = computed(() =>
    buildConnectionTree(this.connections(), this.layout.layout(), this.query()),
  );
  /** "No connections match ‘x’" when the search hides every connection (and no new one is being added). */
  private readonly noMatches = computed(() =>
    this.tree().filtering && this.tree().visible.length === 0 && !this.adding()
      ? noMatchesText('connections', this.query().trim())
      : null,
  );
  private readonly groupSheet = signal<GroupSheet>({ kind: 'none' });
  private readonly list = viewChild(ConnectionListComponent);
  private readonly search = viewChild(SearchFieldComponent);

  private readonly loading = computed(
    () => this.store.connections.isLoading() && !this.store.connections.hasValue(),
  );
  private readonly loadError = computed(() => {
    const error = this.store.loadError();
    return error === null ? null : describeIpcError(error);
  });

  /** A connection just saved, selected once the list reloads with it (until then the list does not show it). */
  private readonly justSaved = signal<string | null>(null);
  private readonly selected = linkedSignal<
    { connections: readonly ConnectionConfig[]; justSaved: string | null },
    string[]
  >({
    source: () => ({ connections: this.connections(), justSaved: this.justSaved() }),
    computation: ({ connections, justSaved }, previous) =>
      justSaved !== null && connections.some((connection) => connection.id === justSaved)
        ? [justSaved]
        : keepSelection(connections, previous?.value),
  });
  private readonly selectedConnection = computed(() => {
    const [id] = this.selected();
    return this.connections().find((connection) => connection.id === id) ?? null;
  });

  private readonly connectingId = this.opener.connectingId;
  /** Cleared when the selection changes. */
  private readonly selectedId = computed(() => this.selected()[0] ?? null);
  /** Whether the list shows the unsaved "New Connection" entry: while selected, or while it has a draft. */
  private readonly adding = computed(
    () => this.selectedId() === NEW_CONNECTION_ID || this.drafts.ids().has(NEW_CONNECTION_ID),
  );
  /** Whether the delete button drops the selected unsaved new entry rather than deleting a saved connection. */
  private readonly droppingNew = computed(() => this.selectedId() === NEW_CONNECTION_ID);
  /** The saved connections whose form has unsaved edits, marked in the list. */
  private readonly edited = computed(() => this.drafts.ids());
  private readonly connectError = linkedSignal<string | null, IpcError | null>({
    source: this.selectedId,
    computation: () => null,
  });
  private readonly connectErrorDescription = computed(() => {
    const error = this.connectError();
    return error === null || error.kind === 'sshUnknownHostKey' ? null : describeIpcError(error);
  });
  /** The SSH server Oxbow does not know yet, when that is why connecting failed: trusting it connects again. */
  private readonly connectHostKey = computed<UnknownHostKey | null>(() => {
    const error = this.connectError();
    return error?.kind === 'sshUnknownHostKey' ? error : null;
  });
  /** The connection the last Connect was for, to connect again once its SSH server is trusted. */
  private readonly connectAttempt = signal<ConnectionConfig | null>(null);

  private readonly sheet = signal<HomeSheet>({ kind: 'none' });
  private readonly deleting = signal(false);
  private readonly deleteError = linkedSignal<HomeSheet, IpcError | null>({
    source: this.sheet,
    computation: () => null,
  });
  private readonly deleteErrorTitle = computed(() => {
    const error = this.deleteError();
    return error === null ? null : describeIpcError(error).title;
  });

  constructor() {
    // The connection of last time could not be reopened at startup: select it, with the error in its form.
    const failure = this.opener.takeStartupFailure();
    if (failure !== null) {
      this.select([failure.connection.id]);
      this.connectAttempt.set(failure.connection);
      this.connectError.set(failure.error);
    }
  }

  private connectById(id: string): void {
    const connection = this.connections().find((candidate) => candidate.id === id);
    if (connection !== undefined) {
      void this.connect(connection);
    }
  }

  private async connect(connection: ConnectionConfig): Promise<void> {
    this.connectError.set(null);
    this.connectAttempt.set(connection);
    try {
      await this.opener.connect(connection);
    } catch (error) {
      this.connectError.set(toIpcError(error));
    }
  }

  /** After the user trusted the SSH server's key: connects again to the connection that hit it. */
  private connectAgain(): void {
    const connection = this.connectAttempt();
    if (connection !== null) {
      void this.connect(connection);
    }
  }

  /** New Connection: selects the unsaved "New Connection" entry, which shows an empty form, or the one left half filled. */
  private startNew(): void {
    this.select([NEW_CONNECTION_ID]);
  }

  /** Moves the selection; the form keeps unsaved edits as a draft (`ConnectionDraftsService`) to resume later. */
  private select(selection: string[]): void {
    if (selection[0] === this.selectedId()) {
      return;
    }
    this.justSaved.set(null);
    this.selected.set(selection);
  }

  /**
   * Right-click on a connection: selects it and shows Connect, Duplicate, Move to Folder ▸, Remove from Folder,
   * Move Up, Move Down and Delete… in a native menu.
   */
  private openConnectionMenu({ id, at }: MenuRequest): void {
    this.select([id]);
    const connection = this.connections().find((candidate) => candidate.id === id);
    if (connection === undefined) {
      return;
    }
    const groups = this.layout.groups();
    const current = groups.find((group) => group.connectionIds.includes(id)) ?? null;
    const entry: LayoutEntry = { kind: 'connection', id };
    const up = stepMove(this.tree(), entry, -1);
    const down = stepMove(this.tree(), entry, 1);
    const place = (groupId: string | null, index: number) =>
      void this.move({ kind: 'item', placement: { id, groupId, index } });
    const items = connectionContextMenu(
      groups,
      { currentGroupId: current?.id ?? null, canMoveUp: up !== null, canMoveDown: down !== null },
      {
        connect: () => void this.connect(connection),
        duplicate: () => void this.duplicate(connection),
        moveTo: (groupId) => place(groupId, Number.MAX_SAFE_INTEGER),
        moveToNewGroup: () => this.groupSheet.set({ kind: 'create', connectionId: id }),
        removeFromGroup: () => place(null, this.indexAfterGroup(current?.id ?? null)),
        moveUp: () => this.moveIfAny(up),
        moveDown: () => this.moveIfAny(down),
        delete: () => this.sheet.set({ kind: 'delete', connection }),
      },
    );
    void this.menus.popup(items, at);
  }

  /** Right-click on a group's header: Rename…, Move Up, Move Down and Delete Folder in a native menu. */
  private openGroupMenu({ id, at }: MenuRequest): void {
    const group = this.layout.groups().find((candidate) => candidate.id === id);
    if (group === undefined) {
      return;
    }
    const entry: LayoutEntry = { kind: 'group', id };
    const up = stepMove(this.tree(), entry, -1);
    const down = stepMove(this.tree(), entry, 1);
    const empty = !this.connections().some((connection) =>
      group.connectionIds.includes(connection.id),
    );
    const items = groupContextMenu(
      { canMoveUp: up !== null, canMoveDown: down !== null, empty },
      {
        rename: () => this.groupSheet.set({ kind: 'rename', group }),
        moveUp: () => this.moveIfAny(up),
        moveDown: () => this.moveIfAny(down),
        delete: () => void this.deleteGroup(group, empty),
      },
    );
    void this.menus.popup(items, at);
  }

  /**
   * Right-click on the list's empty space: New Connection, New Folder… and Import Connections…, instead of the
   * webview's own menu.
   */
  private openListMenu(event: MouseEvent): void {
    event.preventDefault();
    void this.menus.popup([
      { kind: 'item', text: 'New Connection', choose: () => this.startNew() },
      { kind: 'item', text: 'New Folder…', choose: () => this.startNewGroup() },
      { kind: 'separator' },
      { kind: 'item', text: 'Import Connections…', choose: () => this.startImport() },
    ]);
  }

  /** Import Connections…: the sheet that looks for connections other apps and files know. */
  private startImport(): void {
    this.sheet.set({ kind: 'import' });
  }

  /** The imported connections and their groups show in the list; the sheet stays to say what came in. */
  private onImported(): void {
    this.store.refresh();
    this.layout.reload();
  }

  /** New Folder…: asks for the name of an empty group. */
  private startNewGroup(): void {
    this.groupSheet.set({ kind: 'create', connectionId: null });
  }

  /** Deletes an empty group at once; one with connections asks first. Its connections are never deleted. */
  private async deleteGroup(group: ConnectionGroup, empty: boolean): Promise<void> {
    if (!empty) {
      this.groupSheet.set({ kind: 'delete', group });
      return;
    }
    await this.saveGroups(() => this.layout.remove(group.id));
  }

  /** A connection or group dragged or moved by key or menu; a failed save shows under the list. */
  private move(move: ListMove): Promise<void> {
    return this.saveGroups(() => this.layout.move(move));
  }

  /** Move Up or Move Down of a menu, off (null) at either end. */
  private moveIfAny(move: ListMove | null): void {
    if (move !== null) {
      void this.move(move);
    }
  }

  /** The top-level index right after group `groupId`, where Remove from Folder puts its connection. */
  private indexAfterGroup(groupId: string | null): number {
    const index = this.tree().items.findIndex(
      (item) => item.kind === 'group' && item.node.group.id === groupId,
    );
    return index === -1 ? Number.MAX_SAFE_INTEGER : index + 1;
  }

  /** Folding or unfolding a group, remembered for the next launch. */
  private setExpanded(id: string, expanded: boolean): Promise<void> {
    return this.saveGroups(() => this.layout.setCollapsed(id, !expanded));
  }

  private async saveGroups(save: () => Promise<void>): Promise<void> {
    try {
      await save();
    } catch (error) {
      this.connectError.set(toIpcError(error));
    }
  }

  /** ⌘F (Ctrl+F) puts the cursor in the list's search field. */
  private findFromKeyboard(event: KeyboardEvent): void {
    if (!matchesShortcut(event, 'Mod+F', this.platform)) {
      return;
    }
    event.preventDefault();
    this.search()?.focus();
  }

  /** ↓ or Return in the search field moves to the results, to go through them with the arrow keys. */
  private searchKeydown(event: KeyboardEvent): void {
    if (event.key !== 'ArrowDown' && event.key !== 'Enter') {
      return;
    }
    event.preventDefault();
    this.list()?.focusResults();
  }

  private deleteFromKeyboard(event: KeyboardEvent): void {
    if (matchesShortcut(event, this.deleteShortcut, this.platform)) {
      this.askToDeleteSelected();
    }
  }

  /** The delete button: asks before deleting the selected connection; the unsaved new one is just dropped, with its draft. */
  private askToDeleteSelected(): void {
    if (this.droppingNew()) {
      this.drafts.delete(NEW_CONNECTION_ID);
      this.justSaved.set(null);
      const [first] = this.connections();
      this.selected.set(first ? [first.id] : []);
      return;
    }
    const connection = this.selectedConnection();
    if (connection === null) {
      return;
    }
    this.sheet.set({ kind: 'delete', connection });
  }

  /** Selects the saved connection; a new one is selected when the reload that lists it arrives. */
  private onSaved(connection: ConnectionConfig): void {
    if (this.connections().some((candidate) => candidate.id === connection.id)) {
      this.selected.set([connection.id]);
      return;
    }
    this.justSaved.set(connection.id);
  }

  /** Saves a copy of the connection and selects it once the list shows it; a failure shows under the list. */
  private async duplicate(connection: ConnectionConfig): Promise<void> {
    try {
      this.onSaved(await this.store.duplicate(connection));
      // The backend put the copy right after its original.
      this.layout.reload();
    } catch (error) {
      this.connectError.set(toIpcError(error));
    }
  }

  private async confirmDelete(connection: ConnectionConfig): Promise<void> {
    this.deleting.set(true);
    try {
      await this.store.delete(connection.id);
      // The backend took it out of its group and the order.
      this.layout.reload();
      this.drafts.delete(connection.id);
      this.closeSheet();
    } catch (error) {
      this.deleteError.set(toIpcError(error));
    } finally {
      this.deleting.set(false);
    }
  }

  private closeSheet(): void {
    this.sheet.set({ kind: 'none' });
  }

  private closeGroupSheet(): void {
    this.groupSheet.set({ kind: 'none' });
  }
}
