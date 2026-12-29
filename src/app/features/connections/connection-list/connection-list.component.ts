import { CdkDrag, CdkDropList } from '@angular/cdk/drag-drop';
import { NgTemplateOutlet } from '@angular/common';
import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  inject,
  input,
  model,
  output,
} from '@angular/core';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import {
  LucideChevronDown,
  LucideDatabase,
  LucideDatabasePlus,
  LucideFolder,
} from '@lucide/angular';
import { NEW_CONNECTION_ID } from '@connections/new-connection-id';
import { ConnectionAddressPipe } from '@connections/connection-address.pipe';
import { stepMove } from '@connections/groups/step-move';
import { LayoutEntry } from '@connections/ipc/connection-layout';
import { ConnectionGroupNode, ConnectionTree } from '@connections/groups/models/connection-tree';
import { ListMove } from '@shared/folder-list/models/list-move';
import { MenuRequest } from '@connections/models/menu-request';
import { FolderListDrag } from '@shared/folder-list/folder-list-drag';
import { EngineLabelPipe } from '@shared/engines/engine-label.pipe';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';

/**
 * The saved connections as a single-select Angular Aria tree: connections and groups (as folders) in the user's
 * order. Selection follows focus (accent while the list is focused, gray otherwise); each connection row is the
 * name over "engine · host:port". Double click or Return emits `activated`, which connects. ←/→ fold and unfold
 * a group.
 *
 * Rows can be dragged to any place, in or out of a group (`FolderListDrag`). A dragged group folds its connections
 * away while it moves. ⌃⇧↑/↓ moves an item among its siblings. Dragging is off while a search
 * filters the list. The unsaved new entry stays first and is not draggable.
 */
@Component({
  selector: 'app-connection-list',
  imports: [
    Tree,
    TreeItem,
    TreeItemGroup,
    NgTemplateOutlet,
    CdkDropList,
    CdkDrag,
    EngineLabelPipe,
    ConnectionAddressPipe,
    LucideChevronDown,
    LucideDatabase,
    LucideDatabasePlus,
    LucideFolder,
  ],
  templateUrl: './connection-list.component.html',
  host: {
    '[class.dropping-into]': 'drag.dropIntoGroupId() !== null',
    '[class.drop-gap-hidden]': 'drag.gap()?.hidden',
    '[style.--drop-gap-shift.px]': 'drag.gap()?.shift',
    '[style.--drop-gap-depth]': 'drag.gap()?.depth',
  },
  styleUrls: [
    './connection-list.component.css',
    '../../../shared/folder-list/folder-list-drag.css',
  ],
})
export class ConnectionListComponent {
  private readonly injector = inject(Injector);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  readonly tree = input.required<ConnectionTree>();
  /** The selected connection ids (zero or one). */
  readonly selected = model<string[]>([]);
  /** The id of the connection being opened; its row shows "Connecting…". */
  readonly connectingId = input<string | null>(null);
  /** Whether to list the unsaved connection started with New Connection first; it is selected with `NEW_CONNECTION_ID`. */
  readonly adding = input(false);
  /** Ids with unsaved edits in their form, marked in the row (`NEW_CONNECTION_ID` for the new entry). */
  readonly edited = input<ReadonlySet<string>>(new Set());
  readonly activated = output<string>();
  /** A right-click (or ⇧F10) on a connection: the parent shows its native menu. */
  readonly menuRequested = output<MenuRequest>();
  /** A right-click (or ⇧F10) on a group's header: the parent shows the group's native menu. */
  readonly groupMenuRequested = output<MenuRequest>();
  /** A connection or group was dragged, or moved with ⌃⇧↑/↓. */
  readonly moved = output<ListMove>();
  /** The user folded or unfolded a group. */
  readonly expandedChange = output<{ id: string; expanded: boolean }>();

  private readonly newId = NEW_CONNECTION_ID;

  private readonly drag = new FolderListDrag(this.host.nativeElement);

  /**
   * Moves the focus from the search field to the results: to the selected connection if it shows, else to the
   * first one shown, which becomes selected. A click is how the tree moves its focus and selection together.
   */
  focusResults(): void {
    const { visible } = this.tree();
    const [selected] = this.selected();
    const target = visible.find((connection) => connection.id === selected) ?? visible[0];
    if (target === undefined) {
      return;
    }
    const row = this.host.nativeElement.querySelector<HTMLElement>(
      `[data-connection-id="${CSS.escape(target.id)}"]`,
    );
    row?.click();
    row?.focus();
  }

  private onKeydown(event: KeyboardEvent): void {
    const target = event.target instanceof HTMLElement ? event.target : null;
    const connectionId = target?.dataset['connectionId'];
    const groupId = target?.dataset['groupId'];
    if (event.key === 'Enter' && connectionId !== undefined) {
      event.preventDefault();
      this.activated.emit(connectionId);
      return;
    }
    if (isMenuKey(event) && target !== null) {
      this.requestMenu(event, connectionId, groupId, menuAnchor(target));
      return;
    }
    if (!this.isMoveKey(event) || target === null || this.tree().filtering) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    const step = event.key === 'ArrowUp' ? -1 : 1;
    const entry = this.entryOf(connectionId, groupId);
    const move = entry === null ? null : stepMove(this.tree(), entry, step);
    if (move !== null) {
      this.moved.emit(move);
    }
    // Moving the row in the DOM can take the focus away, so it gets it back.
    afterNextRender(() => target.focus(), { injector: this.injector });
  }

  /** The item a row stands for, from its `data-connection-id` or `data-group-id`. */
  private entryOf(
    connectionId: string | undefined,
    groupId: string | undefined,
  ): LayoutEntry | null {
    if (connectionId !== undefined) {
      return { kind: 'connection', id: connectionId };
    }
    if (groupId !== undefined) {
      return { kind: 'group', id: groupId };
    }
    return null;
  }

  /** ⌃⇧↑/↓. */
  private isMoveKey(event: KeyboardEvent): boolean {
    return (
      event.ctrlKey && event.shiftKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')
    );
  }

  /** The drag ended: the row moves where the last pointer position said, if anywhere. */
  private drop(): void {
    const move = this.drag.end();
    if (move !== null) {
      this.moved.emit(move);
    }
  }

  /**
   * Keeps the group's folding in the list's hands: while a search shows every group with a match open, a group
   * folded by hand opens again, since its matches are the point of the search.
   */
  private onExpandedChange(
    node: ConnectionGroupNode,
    expanded: boolean,
    item: TreeItem<string>,
  ): void {
    if (expanded === node.expanded) {
      return;
    }
    if (this.tree().filtering) {
      item.expanded.set(node.expanded);
      return;
    }
    this.expandedChange.emit({ id: node.group.id, expanded });
  }

  private openConnectionMenu(event: MouseEvent, id: string): void {
    this.requestMenu(event, id, undefined, { x: event.clientX, y: event.clientY });
  }

  private openGroupMenu(event: MouseEvent, id: string): void {
    this.requestMenu(event, undefined, id, { x: event.clientX, y: event.clientY });
  }

  private requestMenu(
    event: Event,
    connectionId: string | undefined,
    groupId: string | undefined,
    at: { x: number; y: number },
  ): void {
    if (connectionId !== undefined) {
      event.preventDefault();
      event.stopPropagation();
      this.menuRequested.emit({ id: connectionId, at });
      return;
    }
    if (groupId !== undefined) {
      event.preventDefault();
      event.stopPropagation();
      this.groupMenuRequested.emit({ id: groupId, at });
    }
  }
}
