import { CdkDrag, CdkDropList } from '@angular/cdk/drag-drop';
import { NgTemplateOutlet } from '@angular/common';
import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  signal,
  viewChildren,
} from '@angular/core';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import { LucideChevronDown, LucideFileCode, LucideFolder } from '@lucide/angular';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { buildQueryTree } from '@queries/build-query-tree';
import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQuery } from '@queries/ipc/saved-query';
import { QueryFolderNode } from '@queries/models/query-tree';
import { QueryFoldersService } from '@queries/query-folders.service';
import { QueryOrderService } from '@queries/query-order.service';
import { stepInQueryTree } from '@queries/step-in-query-tree';
import { FolderListDrag } from '@shared/folder-list/folder-list-drag';
import { InlineNameFieldComponent } from '@shared/inline-name-field/inline-name-field.component';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { isMenuKey } from '@shared/context-menu/menu-key';
import { SavedQueryAction } from '@queries/saved-query-menu/saved-query-action';
import { SavedQueryMenuComponent } from '@queries/saved-query-menu/saved-query-menu.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { noMatchesText } from '@shared/outline/no-matches-text';

/**
 * The Queries section's list (an Angular Aria tree): folders and loose queries, in the user's own order (Manual) or
 * sorted, with the folders first. A click opens a query in a tab, or selects the tab already showing it, and folds
 * or unfolds a folder; a double-click or Enter renames either inline; ⌫ asks before deleting. The "…" button of a
 * query (also right-click or ⇧F10) opens its actions menu, and right-click or ⇧F10 opens a folder's.
 *
 * Rows are dragged as in the connection list (`FolderListDrag`), and ⌃⇧↑/↓ moves one among its siblings. While the
 * section is sorted a drag only changes a query's folder, and while a search filters the list nothing is dragged.
 */
@Component({
  selector: 'app-saved-query-list',
  imports: [
    NgTemplateOutlet,
    Tree,
    TreeItem,
    TreeItemGroup,
    LucideChevronDown,
    LucideFileCode,
    LucideFolder,
    ConfirmSheetComponent,
    InlineNameFieldComponent,
    SavedQueryMenuComponent,
    CdkDropList,
    CdkDrag,
  ],
  templateUrl: './saved-query-list.component.html',
  styleUrls: [
    '../../../shared/outline/outline-rows.css',
    './saved-query-list.component.css',
    '../../../shared/folder-list/folder-list-drag.css',
  ],
  host: {
    '(contextmenu)': 'onBackgroundMenu($event)',
    '[class.dropping-into]': 'drag.dropIntoGroupId() !== null',
    '[class.drop-gap-hidden]': 'drag.gap()?.hidden',
    '[style.--drop-gap-shift.px]': 'drag.gap()?.shift',
    '[style.--drop-gap-depth]': 'drag.gap()?.depth',
  },
})
export class SavedQueryListComponent {
  private readonly saved = inject(SavedQueriesService);
  private readonly folders = inject(QueryFoldersService);
  private readonly order = inject(QueryOrderService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly injector = inject(Injector);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** The queries to list (the sidebar filters them by its search text). */
  readonly queries = input.required<readonly SavedQuery[]>();
  /** The sidebar search text, trimmed (empty when not filtering), for the empty-list hint. */
  readonly filterText = input('');

  private readonly drag = new FolderListDrag(this.host.nativeElement, () => !this.order.isManual());
  private readonly queryMenus = viewChildren(SavedQueryMenuComponent);

  private readonly confirming = signal<SavedQuery | null>(null);
  private readonly confirmingFolder = signal<QueryFolder | null>(null);
  private readonly deleting = signal(false);

  private readonly tree = computed(() =>
    this.filterText() === ''
      ? this.order.tree()
      : buildQueryTree(this.folders.folders(), this.queries(), this.order.order(), true),
  );
  private readonly hasRows = computed(() => this.tree().length > 0);
  private readonly error = computed(
    () => this.saved.error() ?? this.folders.error() ?? this.order.error(),
  );
  private readonly emptyText = computed(() =>
    this.filterText() === '' ? 'No saved queries.' : noMatchesText('queries', this.filterText()),
  );
  private readonly selectedIds = computed(() => {
    const id = this.saved.activeQueryId();
    return id === null ? [] : [id];
  });

  private onClick(query: SavedQuery): void {
    if (this.saved.renamingId() === query.id) {
      return;
    }
    this.saved.open(query);
  }

  /** The drag ended: the row moves where the last pointer position said, if anywhere. */
  private drop(): void {
    const move = this.drag.end();
    if (move !== null) {
      void this.order.move(move);
    }
  }

  /** Move to Folder ▸ a folder, or Remove from Folder (null). */
  private moveTo(query: SavedQuery, folderId: string | null): void {
    if (folderId !== null) {
      void this.order.moveInto(query.id, folderId);
      return;
    }
    if (query.folderId !== null) {
      void this.order.moveOut(query.id, query.folderId);
    }
  }

  /** Whether the row can go one place up and down; null where the user's own order does not show. */
  private stepsOf(id: string): { up: boolean; down: boolean } | null {
    if (!this.canStep()) {
      return null;
    }
    const tree = this.order.tree();
    return {
      up: stepInQueryTree(tree, id, -1) !== null,
      down: stepInQueryTree(tree, id, 1) !== null,
    };
  }

  private canStep(): boolean {
    return this.order.isManual() && this.filterText() === '';
  }

  private step(id: string, step: -1 | 1): void {
    const move = this.canStep() ? stepInQueryTree(this.order.tree(), id, step) : null;
    if (move !== null) {
      void this.order.move(move);
    }
  }

  /**
   * Folding a folder is remembered. While a search shows every folder with a match open, one folded by hand opens
   * again, since its matches are the point of the search.
   */
  private onExpandedChange(node: QueryFolderNode, expanded: boolean, item: TreeItem<string>): void {
    if (expanded === node.expanded) {
      return;
    }
    if (this.filterText() !== '' || this.folders.renamingId() === node.folder.id) {
      item.expanded.set(node.expanded);
      return;
    }
    void this.folders.setCollapsed(node.folder.id, !expanded);
  }

  private onKeydown(event: KeyboardEvent): void {
    if (this.saved.renamingId() !== null || this.folders.renamingId() !== null) {
      return;
    }
    const query = this.queryAt(event.target);
    const isStep = event.key === 'ArrowUp' || event.key === 'ArrowDown';
    if (event.ctrlKey && event.shiftKey && isStep) {
      this.onStepKey(event, query?.id ?? this.folderAt(event.target)?.folder.id);
      return;
    }
    if (query !== undefined) {
      this.onQueryKey(event, query);
      return;
    }
    const node = this.folderAt(event.target);
    if (node !== undefined) {
      this.onFolderKey(event, node);
    }
  }

  /** ⌃⇧↑/↓: one place up or down in the user's own order. */
  private onStepKey(event: KeyboardEvent, id: string | undefined): void {
    if (id === undefined) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    const target = event.target;
    this.step(id, event.key === 'ArrowUp' ? -1 : 1);
    // Moving the row in the DOM can take the focus away, so it gets it back.
    if (target instanceof HTMLElement) {
      afterNextRender(() => target.focus(), { injector: this.injector });
    }
  }

  private onQueryKey(event: KeyboardEvent, query: SavedQuery): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      this.saved.startRename(query.id);
      return;
    }
    if (isMenuKey(event)) {
      this.onContextMenu(event, query);
      return;
    }
    if (event.key === 'Backspace' || event.key === 'Delete') {
      event.preventDefault();
      this.confirming.set(query);
    }
  }

  private onFolderKey(event: KeyboardEvent, node: QueryFolderNode): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      this.folders.startRename(node.folder.id);
      return;
    }
    if (isMenuKey(event)) {
      this.openFolderMenu(event, node);
      return;
    }
    if (event.key === 'Backspace' || event.key === 'Delete') {
      event.preventDefault();
      this.deleteFolder(node);
    }
  }

  private onAction(action: SavedQueryAction, query: SavedQuery): void {
    switch (action) {
      case 'rename':
        this.saved.startRename(query.id);
        return;
      case 'duplicate':
        void this.saved.duplicate(query.id);
        return;
      case 'copy-sql':
        void this.saved.copySql(query.id);
        return;
      case 'move-to-new-folder':
        void this.folders.create(query.id);
        return;
      case 'move-up':
        this.step(query.id, -1);
        return;
      case 'move-down':
        this.step(query.id, 1);
        return;
      case 'delete':
        this.confirming.set(query);
    }
  }

  /** Right-click opens the row's native menu at the pointer; ⇧F10 opens it under the "…" button. */
  private onContextMenu(event: Event, query: SavedQuery): void {
    event.preventDefault();
    event.stopPropagation();
    this.queryMenus()
      .find((menu) => menu.queryId() === query.id)
      ?.open(pointerOf(event));
  }

  /** A folder's menu: New Query (in it), Rename, Move Up, Move Down and Delete Folder (with an ellipsis when it asks first). */
  private openFolderMenu(event: Event, node: QueryFolderNode): void {
    event.preventDefault();
    event.stopPropagation();
    const row = (event.target as Element | null)?.closest('.folder')?.querySelector('.folder-row');
    const box = row?.getBoundingClientRect();
    const empty = this.isEmpty(node.folder);
    const { id } = node.folder;
    const steps = this.stepsOf(id);
    const stepItems: NativeMenuItem[] =
      steps === null
        ? []
        : [
            { kind: 'separator' },
            { kind: 'item', text: 'Move Up', enabled: steps.up, choose: () => this.step(id, -1) },
            {
              kind: 'item',
              text: 'Move Down',
              enabled: steps.down,
              choose: () => this.step(id, 1),
            },
          ];
    void this.menus.popup(
      [
        {
          kind: 'item',
          text: 'New Query',
          choose: () => void this.newQueryIn(node.folder),
        },
        { kind: 'separator' },
        { kind: 'item', text: 'Rename', choose: () => this.folders.startRename(id) },
        ...stepItems,
        { kind: 'separator' },
        {
          kind: 'item',
          text: empty ? 'Delete Folder' : 'Delete Folder…',
          choose: () => this.deleteFolder(node),
        },
      ],
      pointerOf(event) ?? (box === undefined ? undefined : { x: box.left, y: box.bottom }),
    );
  }

  /** Right-click on the list's empty space: New Query and New Folder. */
  private onBackgroundMenu(event: MouseEvent): void {
    event.preventDefault();
    void this.menus.popup(
      [
        { kind: 'item', text: 'New Query', choose: () => void this.saved.create({ rename: true }) },
        { kind: 'item', text: 'New Folder', choose: () => void this.folders.create() },
      ],
      { x: event.clientX, y: event.clientY },
    );
  }

  private async newQueryIn(folder: QueryFolder): Promise<void> {
    await this.folders.setCollapsed(folder.id, false);
    await this.saved.create({ rename: true, folderId: folder.id });
  }

  /** An empty folder goes at once; one with queries asks first. */
  private deleteFolder(node: QueryFolderNode): void {
    if (this.isEmpty(node.folder)) {
      void this.folders.remove(node.folder.id);
      return;
    }
    this.confirmingFolder.set(node.folder);
  }

  private async confirmDelete(): Promise<void> {
    const query = this.confirming();
    if (query === null) {
      return;
    }
    this.deleting.set(true);
    await this.saved.remove(query.id);
    this.deleting.set(false);
    this.confirming.set(null);
  }

  private async confirmDeleteFolder(): Promise<void> {
    const folder = this.confirmingFolder();
    if (folder === null) {
      return;
    }
    this.deleting.set(true);
    const done = await this.folders.remove(folder.id);
    this.deleting.set(false);
    if (done) {
      this.confirmingFolder.set(null);
    }
  }

  /** Empty of every query, not only of those the search shows. */
  private isEmpty(folder: QueryFolder): boolean {
    return !this.saved.queries().some((query) => query.folderId === folder.id);
  }

  private queryAt(target: EventTarget | null): SavedQuery | undefined {
    if (!(target instanceof HTMLElement)) {
      return undefined;
    }
    const id = target.closest<HTMLElement>('[data-query-id]')?.dataset['queryId'];
    return this.saved.queries().find((query) => query.id === id);
  }

  private folderAt(target: EventTarget | null): QueryFolderNode | undefined {
    if (!(target instanceof HTMLElement)) {
      return undefined;
    }
    const id = target.closest<HTMLElement>('[data-folder-id]')?.dataset['folderId'];
    const item = this.tree().find((candidate) => candidate.id === id);
    return item?.kind === 'folder' ? item.node : undefined;
  }
}

/** A right-click's window coordinates; undefined for ⇧F10, which opens the menu under the row. */
function pointerOf(event: Event): { x: number; y: number } | undefined {
  return event instanceof MouseEvent && event.type === 'contextmenu'
    ? { x: event.clientX, y: event.clientY }
    : undefined;
}
