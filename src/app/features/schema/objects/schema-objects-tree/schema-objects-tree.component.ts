import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, signal } from '@angular/core';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import {
  LucideCalendarClock,
  LucideChevronDown,
  LucideCog,
  LucideHash,
  LucideSquareFunction,
  LucideTags,
  LucideWorkflow,
} from '@lucide/angular';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';
import { noMatchesText } from '@shared/outline/no-matches-text';
import { ObjectDefinitionSheetComponent } from '@schema/objects/object-definition-sheet/object-definition-sheet.component';
import { objectMenuItems } from '@schema/objects/object-menu-items';
import { SchemaObjectsService } from '@schema/objects/schema-objects.service';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { ObjectItem } from '@schema/models/object-item';
import { SchemaBrowserService } from '@schema/schema-browser.service';
import { refreshMenuItems } from '@schema/schema-tree/table-menu-items';
import { SessionStateService } from '@session/session-state.service';
import { TabsService } from '@tabs/tabs.service';
import { opensInTab } from '@schema/objects/opens-in-tab';

/**
 * The tree of the sidebar's Objects section: per schema, Functions, Procedures, Sequences, Types and Events
 * (only the ones with objects), each row with a muted detail. Same Aria tree and click semantics as the
 * table tree:
 *
 * - a double-click or Enter on an object opens its definition: a function or procedure in a tab where it can
 *   be edited, a sequence, type or event in a sheet; a click only selects it;
 * - a right-click shows a native menu (Open Definition, Copy Name, Refresh);
 * - a failed schema shows a Retry row.
 */
@Component({
  selector: 'app-schema-objects-tree',
  imports: [
    NgTemplateOutlet,
    Tree,
    TreeItem,
    TreeItemGroup,
    ObjectDefinitionSheetComponent,
    LucideCalendarClock,
    LucideChevronDown,
    LucideCog,
    LucideHash,
    LucideSquareFunction,
    LucideTags,
    LucideWorkflow,
  ],
  templateUrl: './schema-objects-tree.component.html',
  styleUrls: ['../../../../shared/outline/outline-rows.css', './schema-objects-tree.component.css'],
})
export class SchemaObjectsTreeComponent {
  private readonly browser = inject(SchemaBrowserService);
  private readonly objects = inject(SchemaObjectsService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);

  private readonly rows = this.objects.rows;
  /** Set while the search matches no object, as the hint shown in place of the tree. */
  private readonly noMatches = computed(() =>
    this.browser.filtering() && this.rows().length === 0
      ? noMatchesText('objects', this.browser.filterText())
      : null,
  );
  private readonly sessionId = this.browser.sessionId;
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? null);
  private readonly selectedId = signal<string | null>(null);
  private readonly selectedIds = computed(() => {
    const id = this.selectedId();
    return id === null ? [] : [id];
  });
  /** The object whose definition sheet is open. */
  private readonly viewing = signal<ObjectSelection | null>(null);

  private onSelectionChange(ids: string[]): void {
    const id = ids[0];
    if (id !== undefined && this.objectOf(id) !== undefined) {
      this.selectedId.set(id);
    }
  }

  private onExpandedChange(node: ObjectItem, expanded: boolean): void {
    if (expanded !== node.expanded) {
      this.browser.setExpanded(node.id, expanded);
    }
  }

  private onRowClick(node: ObjectItem): void {
    if (node.type === 'status' && node.status === 'error') {
      void this.objects.load(node.schema);
    }
  }

  private onRowDoubleClick(node: ObjectItem): void {
    if (node.type === 'object') {
      this.open(node.object);
    }
  }

  private onEnter(event: Event): void {
    const id =
      event.target instanceof HTMLElement
        ? event.target.closest<HTMLElement>('[data-node-id]')?.dataset['nodeId']
        : undefined;
    const node = id === undefined ? undefined : findNode(this.rows(), id);
    if (node?.type === 'object') {
      this.open(node.object);
    } else if (node?.type === 'status' && node.status === 'error') {
      void this.objects.load(node.schema);
    }
  }

  private onContextMenu(event: MouseEvent, node: ObjectItem): void {
    if (this.showMenu(node, { x: event.clientX, y: event.clientY })) {
      event.preventDefault();
    }
  }

  /** ⇧F10 or the ContextMenu key on the focused row: its menu under the row. */
  private onKeydown(event: KeyboardEvent): void {
    if (!isMenuKey(event)) {
      return;
    }
    const item =
      event.target instanceof HTMLElement
        ? event.target.closest<HTMLElement>('[data-node-id]')
        : null;
    const id = item?.dataset['nodeId'];
    const node = id === undefined ? undefined : findNode(this.rows(), id);
    const row = item?.querySelector(':scope > .row');
    if (node !== undefined && row && this.showMenu(node, menuAnchor(row))) {
      event.preventDefault();
    }
  }

  /** Shows the node's native menu at `at`; false (and no menu) for a status row. */
  private showMenu(node: ObjectItem, at: { x: number; y: number }): boolean {
    const refreshEnabled = !this.browser.isRefreshing();
    if (node.type === 'object') {
      this.selectedId.set(node.id);
      void this.menus.popup(
        objectMenuItems(
          {
            openDefinition: () => this.open(node.object),
            copyName: () => this.copy(node.object.ref.name),
            refresh: () => this.browser.refresh(),
          },
          refreshEnabled,
        ),
        at,
      );
      return true;
    }
    if (node.type === 'status') {
      return false;
    }
    void this.menus.popup(
      refreshMenuItems(() => this.browser.refresh(), refreshEnabled),
      at,
    );
    return true;
  }

  private open(object: ObjectSelection): void {
    if (opensInTab(object.ref.kind)) {
      this.tabs.openDefinition(object);
      return;
    }
    this.viewing.set(object);
  }

  private objectOf(id: string): ObjectSelection | undefined {
    const node = findNode(this.rows(), id);
    return node?.type === 'object' ? node.object : undefined;
  }

  private copy(text: string): void {
    navigator.clipboard.writeText(text).catch(() => undefined);
  }
}

function findNode(rows: readonly ObjectItem[], id: string): ObjectItem | undefined {
  const stack: ObjectItem[] = [...rows];
  while (stack.length > 0) {
    const node = stack.pop();
    if (node?.id === id) {
      return node;
    }
    stack.push(...(node?.children ?? []));
  }
  return undefined;
}
