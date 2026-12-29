import { NgTemplateOutlet } from '@angular/common';
import { Component, ElementRef, computed, inject, input, output } from '@angular/core';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import {
  LucideChevronDown,
  LucideEye,
  LucideKey,
  LucideLayers,
  LucideTable,
  LucideTriangleAlert,
  LucideWorkflow,
} from '@lucide/angular';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { noMatchesText } from '@shared/outline/no-matches-text';
import { formatIdentifier } from '@editor/completion/quote-identifier';
import { schemaMenuItems } from '@schema/schema-tree/schema-menu-items';
import { tableMenuItems } from '@schema/schema-tree/table-menu-items';
import { SessionStateService } from '@session/session-state.service';
import { SchemaGroup } from '@schema/models/schema-group';
import { TableSelection } from '@schema/models/table-selection';
import { TreeNode } from '@schema/models/tree-node-base';
import { SchemaBrowserService } from '@schema/schema-browser.service';

/** Widths (in %) of the placeholder rows shown while the schema loads. */
const SKELETON_WIDTHS = [46, 62, 38, 54, 70, 42] as const;

/**
 * The tree of one sidebar section, Tables or Views, over the sidebar's `SchemaBrowserService`. Built on
 * Angular Aria's tree for arrows, Home, End and type-ahead, with Finder-like click semantics instead of
 * Aria's click-to-expand:
 *
 * - a click on a table or view opens it (`openTable`); a click on its chevron, or a double-click, shows
 *   its columns;
 * - Enter opens, Right and Left expand and collapse;
 * - with several schemas, a schema row is a folder: a click toggles it;
 * - a right-click on a table or view shows its native menu (Open, Open Structure, Import Data for a table,
 *   Copy Name, Copy Qualified Name, Refresh), and on a schema row one with Open Diagram, Import Data and
 *   Refresh.
 */
@Component({
  selector: 'app-schema-tree',
  imports: [
    NgTemplateOutlet,
    Tree,
    TreeItem,
    TreeItemGroup,
    LucideChevronDown,
    LucideEye,
    LucideKey,
    LucideLayers,
    LucideTable,
    LucideTriangleAlert,
    LucideWorkflow,
  ],
  templateUrl: './schema-tree.component.html',
  styleUrls: ['../../../shared/outline/outline-rows.css', './schema-tree.component.css'],
})
export class SchemaTreeComponent {
  private readonly browser = inject(SchemaBrowserService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly imports = inject(ImportSheetService);

  /** Which section this tree lists. */
  readonly group = input.required<SchemaGroup>();

  /** A table or view was opened: a click on it, or Enter. */
  readonly openTable = output<TableSelection>();

  /** A table or view was asked to open on its Structure view. */
  readonly openStructure = output<TableSelection>();

  /** A schema's diagram was asked for, from its row's menu. */
  readonly openDiagram = output<string>();

  private readonly skeletonWidths = SKELETON_WIDTHS;

  private readonly rows = computed(() =>
    this.group() === 'tables' ? this.browser.tableRows() : this.browser.viewRows(),
  );
  private readonly state = computed(() =>
    this.group() === 'tables' ? this.browser.tablesState() : this.browser.viewsState(),
  );
  private readonly label = computed(() => (this.group() === 'tables' ? 'Tables' : 'Views'));
  private readonly emptyText = computed(() =>
    this.group() === 'tables' ? 'This database has no tables yet.' : 'No views.',
  );
  private readonly noMatchesText = computed(() =>
    noMatchesText(this.group() === 'tables' ? 'tables' : 'views', this.browser.filterText()),
  );
  private readonly selectedIds = computed(() => {
    const id = this.browser.selectedId();
    return id === null ? [] : [id];
  });

  /**
   * The table row whose press Aria is about to turn into an expand toggle: a click on a table row only opens
   * it. Set by a capturing `pointerdown` on the host, which runs before any of Aria's handlers whatever the
   * engine's event order (a microtask reset was too early in WKWebView). Cleared when the toggle is undone,
   * by the next press, or by any key, so keyboard expansion is never undone.
   */
  private undoToggleOf: string | null = null;

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const capture = { capture: true };
    listenUntilDestroyed(host, 'pointerdown', (event) => this.markRowPress(event), capture);
    listenUntilDestroyed(host, 'keydown', () => (this.undoToggleOf = null), capture);
  }

  private markRowPress(event: PointerEvent): void {
    this.undoToggleOf = null;
    const target = event.target;
    if (event.button !== 0 || !(target instanceof Element) || target.closest('.chevron') !== null) {
      return;
    }
    const id = target.closest<HTMLElement>('[data-node-id]')?.dataset['nodeId'];
    if (id !== undefined && this.browser.tableOf(id) !== undefined) {
      this.undoToggleOf = id;
    }
  }

  private onSelectionChange(ids: string[]): void {
    const id = ids[0];
    if (id === undefined || this.browser.tableOf(id) === undefined) {
      return;
    }
    this.browser.selectedId.set(id);
  }

  private onExpandedChange(node: TreeNode, expanded: boolean, item: TreeItem<string>): void {
    if (expanded === node.expanded) {
      return;
    }
    if (this.undoToggleOf === node.id) {
      this.undoToggleOf = null;
      item.expanded.set(node.expanded);
      return;
    }
    this.browser.setExpanded(node.id, expanded);
  }

  private onRowClick(event: MouseEvent, node: TreeNode): void {
    if (node.type === 'status' && node.status === 'error') {
      void this.browser.loadColumns(node.tableId);
      return;
    }
    if (node.type !== 'table') {
      return;
    }
    const onChevron = event.target instanceof Element && event.target.closest('.chevron') !== null;
    if (onChevron) {
      return;
    }
    this.open(node.id);
  }

  private onRowDoubleClick(event: MouseEvent, node: TreeNode): void {
    if (node.type !== 'table') {
      return;
    }
    const onChevron = event.target instanceof Element && event.target.closest('.chevron') !== null;
    if (onChevron) {
      return;
    }
    this.browser.setExpanded(node.id, !node.expanded);
  }

  private onContextMenu(event: MouseEvent, node: TreeNode): void {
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

  /** Shows the node's native menu at `at`; false (and no menu) for a node that has none. */
  private showMenu(node: TreeNode, at: { x: number; y: number }): boolean {
    const refreshEnabled = !this.browser.isRefreshing();
    if (node.type === 'schema') {
      void this.menus.popup(
        schemaMenuItems(
          () => this.openDiagram.emit(node.label),
          this.imports.available() ? () => this.importInto(node.label, null) : null,
          () => this.browser.refresh(),
          refreshEnabled,
        ),
        at,
      );
      return true;
    }
    const selection = node.type === 'table' ? this.browser.tableOf(node.id) : undefined;
    if (selection === undefined) {
      return false;
    }
    this.browser.selectedId.set(node.id);
    void this.menus.popup(
      tableMenuItems(
        {
          open: () => this.open(node.id),
          openStructure: () => this.openStructure.emit(selection),
          copyName: () => this.copy(selection.table),
          copyQualifiedName: () => this.copy(this.qualifiedName(selection)),
          refresh: () => this.browser.refresh(),
          importData:
            selection.kind === 'table'
              ? () => this.importInto(selection.schema, selection.table)
              : null,
        },
        refreshEnabled,
        this.imports.available(),
      ),
      at,
    );
    return true;
  }

  /** The open panel, then the Import Data sheet into `table`, or into a new table of `schema` when null. */
  private importInto(schema: string, table: string | null): void {
    const sessionId = this.browser.sessionId();
    if (sessionId !== null) {
      void this.imports.start(sessionId, schema, table, this.browser.tableNamesIn(schema));
    }
  }

  /** `schema.table`, each part quoted only when the engine needs it. */
  private qualifiedName(selection: TableSelection): string {
    const engine = this.sessionState.connection()?.engine;
    return engine === undefined
      ? `${selection.schema}.${selection.table}`
      : `${formatIdentifier(engine, selection.schema)}.${formatIdentifier(engine, selection.table)}`;
  }

  private copy(text: string): void {
    navigator.clipboard.writeText(text).catch(() => undefined);
  }

  private onEnter(event: Event): void {
    const target = event.target;
    if (!(target instanceof HTMLElement)) {
      return;
    }
    const id = target.closest<HTMLElement>('[data-node-id]')?.dataset['nodeId'];
    if (id === undefined) {
      return;
    }
    if (this.browser.tableOf(id) !== undefined) {
      this.open(id);
      return;
    }
    const status = findNode(this.rows(), id);
    if (status?.type === 'status' && status.status === 'error') {
      void this.browser.loadColumns(status.tableId);
    }
  }

  private open(id: string): void {
    const selection = this.browser.tableOf(id);
    if (selection === undefined) {
      return;
    }
    this.browser.selectedId.set(id);
    this.openTable.emit(selection);
  }
}

function findNode(rows: readonly TreeNode[], id: string): TreeNode | undefined {
  const stack: TreeNode[] = [...rows];
  while (stack.length > 0) {
    const node = stack.pop();
    if (node?.id === id) {
      return node;
    }
    stack.push(...(node?.children ?? []));
  }
  return undefined;
}
