import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  linkedSignal,
  model,
  output,
  viewChild,
} from '@angular/core';
import {
  LucideArrowDown,
  LucideArrowUp,
  LucideArrowUpDown,
  LucidePlus,
  LucideTableProperties,
} from '@lucide/angular';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { Row } from '@core/ipc/common/row';
import { SortKey } from '@core/ipc/common/sort-key';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';
import { CellEditorPopoverComponent } from '@row-edits/cell-editor-popover/cell-editor-popover.component';
import { EditBuffer } from '@row-edits/edit-buffer';
import { GridValue } from '@shared/cells/grid-value';
import { CellEditCommit } from '@row-edits/models/cell-edit-commit';
import { PendingSql } from '@row-edits/models/pending-sql';
import { SqlPreviewSource } from '@row-edits/models/sql-preview-source';
import { previewText } from '@row-edits/preview-text';
import { RowEdits } from '@row-edits/models/edit-state';
import { PendingChangesBarComponent } from '@row-edits/pending-changes-bar/pending-changes-bar.component';
import { ColumnLabelComponent } from '@results/grid/column-label/column-label.component';
import { ColumnResizeHandleDirective } from '@results/grid/columns/column-resize-handle.directive';
import { cellMenuItems } from '@results/grid/menus/cell-menu-items';
import { columnSortStates } from '@results/grid/columns/column-sort-states';
import { CodeFontService } from '@shared/display/code-font.service';
import { editSessionFor } from '@results/grid/editing/edit-session-for';
import { edgePosition } from '@results/grid/selection/edge-position';
import { fieldEdits } from '@results/grid/editing/field-edits';
import { fieldValues } from '@results/grid/selection/field-values';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { gridKeyCommand } from '@results/grid/keyboard/grid-key-command';
import { PLATFORM } from '@shared/platform/platform.token';
import { transposeShortcut } from '@results/grid/transpose-shortcut';
import { gridViewRows } from '@results/grid/grid-view-rows';
import { headerMenuItems } from '@results/grid/menus/header-menu-items';
import { nextSort } from '@results/grid/columns/next-sort';
import { GridSelection } from '@results/grid/selection/grid-selection';
import { CellPosition } from '@results/grid/selection/models/cell-position';
import { CellRange } from '@results/grid/selection/models/cell-range';
import { EditSession } from '@row-edits/models/edit-session';
import { GridCommand, GridEdge } from '@results/grid/keyboard/models/grid-command';
import { ResultsGridRowComponent } from '@results/grid/results-grid-row/results-grid-row.component';
import { sameItems } from '@results/grid/same-items';
import { transposeCommand } from '@results/grid/transpose/transpose-command';
import { TransposedWidths } from '@results/grid/transpose/transposed-widths';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { ColumnFinderComponent } from '@results/grid/column-finder/column-finder.component';
import { ColumnFind } from '@results/grid/column-finder/models/column-find';
import { GridColumnLayout } from '@results/grid/columns/grid-column-layout';
import { referenceMenuItems } from '@results/grid/references/reference-menu-items';
import { CellAnchor } from '@results/grid/cell-anchor';
import { GridPeek } from '@results/grid/references/grid-peek';
import { ReferencePeekComponent } from '@results/grid/references/reference-peek/reference-peek.component';
import { RowReferences, RowsRequest } from '@results/grid/references/models/row-references';
import { ColumnLayout, NO_COLUMN_LAYOUT } from '@results/grid/columns/models/column-layout';
import { ColumnWidths } from '@results/grid/columns/column-widths';
import { GridTracks } from '@results/grid/columns/grid-tracks';
import { GridCopy } from '@results/grid/copy/grid-copy';
import { SelectionEdits } from '@results/grid/editing/selection-edits';
import { GridScreen } from '@results/grid/screen/grid-screen';

let nextGridId = 0;

/**
 * The results grid: a native `<table>` for one page of rows (at most 500), with a sticky header and row-number
 * column, resizable columns, cell/range/row/column selection, ARIA grid keyboard navigation with a roving
 * tabindex, `⌘C` as TSV, and editing when `editable` is on. Double-click, `↵`/F2 or typing opens the cell
 * editor popover anchored to the cell; a read-only grid opens it read-only, to read and copy a value.
 *
 * `transposed` flips it: each record becomes a column headed by its row number and each
 * column of the result a row headed by its label. Selection, the edit buffer and every command work on
 * records and columns of the result, so both orientations share them; only what is shown, the keys and
 * pointer positions on screen, and the copied text are turned around.
 *
 * Edits collect in `buffer` (an `EditBuffer` over this grid's inputs) and are shown with the edit-state colors;
 * the floating bar's Save emits them as `PendingChange[]`. The buffer empties when `rows` changes, so after a
 * successful save the coordinator reloads the page and the grid starts clean.
 */
@Component({
  selector: 'app-results-grid',
  imports: [
    ResultsGridRowComponent,
    ColumnLabelComponent,
    ColumnResizeHandleDirective,
    CellEditorPopoverComponent,
    PendingChangesBarComponent,
    IconButtonComponent,
    ColumnFinderComponent,
    ReferencePeekComponent,
    LucideArrowDown,
    LucideArrowUp,
    LucideArrowUpDown,
    LucidePlus,
    LucideTableProperties,
  ],
  templateUrl: './results-grid.component.html',
  styleUrl: './results-grid.component.css',
  host: {
    '[style.--lead-width.px]': 'tracks.lead()',
    '[style.--pinned-width.px]': 'pinnedWidth()',
    '(copy)': 'onCopyEvent($event)',
    '(document:mouseup)': 'endDrag()',
  },
})
export class ResultsGridComponent {
  readonly columns = input.required<readonly ColumnMeta[]>();
  /** The page's rows. */
  readonly rows = input.required<readonly Row[]>();
  /** Whether the rows may be edited; editing also needs every `keyColumns` column in the result. */
  readonly editable = input(false);
  /** Primary key columns by name, which updates and deletes use to find their row. */
  readonly keyColumns = input<readonly string[]>([]);
  /** Rows before this page, so row numbers continue across pages (`QueryRun.pageOffset`). */
  readonly rowOffset = input(0);
  /** While the coordinator saves: the bar's buttons are disabled and the grid takes no new edits. */
  readonly saving = input(false);
  /** While the rows are on their way: an empty page shows nothing rather than "No rows". */
  readonly loading = input(false);
  /** Records shown as columns; the corner button toggles it. Bind it to keep the mode per result. */
  readonly transposed = model(false);
  /** Whether the column finder is open: ⌘J and the header menu open it here, a toolbar button from outside. */
  readonly findingColumn = model(false);
  /** Where View SQL and Preview SQL get the SQL the edits would run; `null` hides both. */
  readonly sqlPreview = input<SqlPreviewSource | null>(null);
  /** The engine the rows come from, which decides how some type names are edited (MySQL's `bit`). */
  readonly engine = input<EngineKind | null>(null);
  /** Hidden and pinned columns, by name; the header menu changes it. Bind it to keep it per tab. */
  readonly columnLayout = model<ColumnLayout>(NO_COLUMN_LAYOUT);
  /**
   * The foreign keys around the grid's rows, placed on its columns: the cell menu's Open Referenced Row and
   * Show Referencing Rows, and the peek at the row a key cell points at; `null` for none.
   */
  readonly references = input<RowReferences | null>(null);

  /**
   * The sort the rows came in, which puts a sort button in each column header; `null` (the default) means
   * the rows cannot be re-sorted and hides the buttons.
   */
  readonly sort = input<readonly SortKey[] | null>(null);
  /**
   * Why the owner cannot sort right now (the rows are still arriving, say), shown as the sort buttons'
   * tooltip; it disables them and the header menu's sort items. `null` lets the user sort.
   */
  readonly sortBlocked = input<string | null>(null);

  /** The pending changes, when the user clicks Save. */
  readonly save = output<PendingChange[]>();
  /** The sort a header's sort button asks for; the owner reloads the rows in that order. */
  readonly sortChange = output<SortKey[]>();
  /** Rows the cell menu asks to open in their table: a referenced row, or the rows referencing one. */
  readonly openRows = output<RowsRequest>();

  /** The pending edits of this page. Read `hasChanges()` to guard navigation away from the page. */
  readonly buffer = new EditBuffer({
    columns: this.columns,
    rows: this.rows,
    keyColumns: this.keyColumns,
  });

  private readonly menus = inject(NativeMenuIpcService);
  private readonly platform = inject(PLATFORM);
  private readonly transposeShortcut = transposeShortcut(this.platform);
  /** How the sort tooltip names a Shift-click: ⇧-click on macOS, Shift-click elsewhere. */
  private readonly shiftClick = this.platform === 'macos' ? '⇧-click' : 'Shift-click';
  private readonly injector = inject(Injector);
  private readonly table = viewChild.required<ElementRef<HTMLTableElement>>('table');
  private readonly scroller = viewChild.required<ElementRef<HTMLElement>>('scroller');
  /** The CSS anchor name the open editor hangs from; set on the edited cell's element. */
  private readonly editorAnchor = new CellAnchor(`--ox-cell-editor-${nextGridId++}`);
  /** The row a foreign key cell points at, shown over the grid. */
  private readonly peek = new GridPeek();
  /** Per column, whether it holds a foreign key the grid can follow, for the cells' peek buttons. */
  private readonly linkColumns = computed(() => {
    const outgoing = this.references()?.outgoing ?? [];
    return this.columns().map((_, col) =>
      outgoing.some((link) => link.key.some((column) => column.col === col)),
    );
  });
  private dragging = false;
  /** The orientation last rendered, to bring the active cell into view after a toggle. */
  private renderedTransposed: boolean | null = null;

  private readonly canEdit = computed(() => this.editable() && this.buffer.canEdit());
  /**
   * Whether an edit can start now. Not while saving: the reload after the save resets the buffer, so an edit
   * made meanwhile would be lost without a word.
   */
  private readonly canChange = computed(() => this.canEdit() && !this.saving());
  /** What Preview SQL in the pending changes bar shows: every statement Save would run. */
  private readonly pendingSql = computed<PendingSql | null>(() => {
    const source = this.sqlPreview();
    if (source === null) {
      return null;
    }
    const changes = [...this.buffer.changes()];
    return { engine: source.engine, load: () => source.preview(changes).then(previewText) };
  });
  private readonly size = computed(() => ({
    rows: this.buffer.rowCount(),
    cols: this.columns().length,
  }));
  /** In records and columns of the result, whichever way the grid is shown. */
  private readonly selection = new GridSelection(this.size);
  /** The selected rectangle in rows and columns of the page (inserted rows included), for Export. */
  readonly selectedRange = this.selection.range;
  /** The grid's text size; changing it in Settings starts the column widths over. */
  private readonly fontSize = inject(CodeFontService).gridSize;
  private readonly columnWidths = new ColumnWidths({
    columns: this.columns,
    fontSize: this.fontSize,
  });
  private readonly layout = new GridColumnLayout({
    columns: this.columns,
    layout: this.columnLayout,
    widths: this.columnWidths.widths,
  });
  /** What the open finder found; nothing while it is closed. */
  private readonly columnFind = linkedSignal<boolean, ColumnFind>({
    source: this.findingColumn,
    computation: () => ({ matches: [], current: null }),
  });
  /** Per column, whether it matches the finder's text, to mark its header. */
  private readonly findMatches = computed(() => {
    const matches = new Set(this.columnFind().matches);
    return this.columns().map((_, col) => matches.has(col));
  });
  /** The width the pinned columns cover, which a cell scrolled into view must clear. */
  private readonly pinnedWidth = computed(() =>
    this.transposed() ? 0 : this.layout.pinnedWidth(),
  );
  private readonly transposedWidths = new TransposedWidths({
    columns: this.columns,
    rows: this.rows,
    recordCount: this.buffer.rowCount,
    fontSize: this.fontSize,
  });
  private readonly tracks = new GridTracks({
    transposed: this.transposed,
    rowOffset: this.rowOffset,
    recordCount: this.buffer.rowCount,
    canEdit: this.canEdit,
    visibleWidths: this.layout.visibleWidths,
    transposedWidths: this.transposedWidths,
  });
  private readonly screen = new GridScreen({
    table: this.table,
    scroller: this.scroller,
    host: inject<ElementRef<HTMLElement>>(ElementRef).nativeElement,
    document: inject(DOCUMENT),
    transposed: this.transposed,
    active: this.selection.active,
  });
  private readonly copy = new GridCopy({
    columns: this.columns,
    buffer: this.buffer,
    range: this.selection.range,
    transposed: this.transposed,
    sqlPreview: this.sqlPreview,
    clipboard: inject(CLIPBOARD),
  });
  private readonly selectionEdits = new SelectionEdits({
    columns: this.columns,
    buffer: this.buffer,
    range: this.selection.range,
    canChange: this.canChange,
  });

  /** Why sorting is disabled now, or null when a sort button may be pressed. */
  private readonly sortHint = computed(() => {
    if (this.buffer.hasChanges()) {
      return 'Save or discard the changes to sort';
    }
    return this.sortBlocked();
  });
  /** Each column's sort state, or null when the grid cannot sort. */
  private readonly sortStates = computed(() => {
    const sort = this.sort();
    return sort === null ? null : columnSortStates(this.columns(), sort);
  });

  /** The records: rows of the normal grid, column headers of the transposed one. */
  private readonly viewRows = computed(() =>
    gridViewRows(this.rows(), this.buffer, this.rowOffset()),
  );
  /** Transposed grid: each record's state, one array shared by every row while no state changes. */
  private readonly recordStates = computed(() => this.viewRows().map((row) => row.state), {
    equal: sameItems,
  });
  /** Transposed grid: per column of the result, every record's value before edits. */
  private readonly fieldValues = linkedSignal({
    source: () => ({
      count: this.columns().length,
      rows: this.rows(),
      inserted: this.buffer.inserted(),
    }),
    computation: ({ count, rows, inserted }, previous): GridValue[][] =>
      fieldValues(count, rows, inserted, previous?.value),
  });
  /** Transposed grid: per column of the result, its edited cells by record. */
  private readonly fieldEdits = linkedSignal({
    source: () => ({ edits: this.buffer.edits(), count: this.columns().length }),
    computation: ({ edits, count }, previous): (RowEdits | undefined)[] =>
      fieldEdits(count, edits, previous?.value),
  });

  /** The open cell editor; closed whenever the page, its columns or the orientation change. */
  private readonly editing = linkedSignal({
    source: () => ({ rows: this.rows(), columns: this.columns(), transposed: this.transposed() }),
    computation: (): EditSession | null => null,
  });
  /** For View SQL: the change the edited row would save with a given value. */
  private readonly editorChangeFor = computed(() => {
    const session = this.editing();
    if (session === null || session.readOnly) {
      return null;
    }
    return (value: GridValue) => this.buffer.changeWith(session.row, session.col, value);
  });

  constructor() {
    afterRenderEffect(() => {
      const transposed = this.transposed();
      const toggled = this.renderedTransposed !== null && this.renderedTransposed !== transposed;
      this.renderedTransposed = transposed;
      if (toggled) {
        this.screen.revealActive();
      }
    });
  }

  /** Appends an empty row for insert and puts focus on its first cell. Does nothing unless editable. */
  addRow(): void {
    if (!this.canChange()) {
      return;
    }
    const row = this.buffer.addRow();
    this.selection.moveTo({ row, col: 0 });
    afterNextRender(() => this.screen.focusActive(), { injector: this.injector });
  }

  /** Scrolls the rows back to the first one and the first column. */
  scrollToTop(): void {
    this.scroller().nativeElement.scrollTo({ top: 0, left: 0 });
  }

  /** Drops every pending change and closes the editor. */
  discardChanges(): void {
    this.closeEditor();
    this.buffer.discard();
  }

  private toggleTransposed(): void {
    this.transposed.update((transposed) => !transposed);
  }

  private toggleSort(column: string, additive: boolean): void {
    const sort = this.sort();
    if (sort === null || this.sortHint() !== null) {
      return;
    }
    this.sortChange.emit(nextSort(sort, column, additive));
  }

  private emitSave(): void {
    this.save.emit(this.buffer.changes());
  }

  private onMouseDown(event: MouseEvent): void {
    if (event.button !== 0) {
      return;
    }
    const target = event.target as Element;
    // The sort button is a control of its own, not a click that selects the column.
    if (target.closest('button.sort') !== null) {
      return;
    }
    const header = target.closest('thead th[data-col]');
    if (header !== null) {
      event.preventDefault();
      this.selectScreenColumn(Number(header.getAttribute('data-col')), event.shiftKey);
      this.screen.focusActive();
      return;
    }
    const row = this.screen.rowOf(target);
    if (row === null) {
      return;
    }
    if (target.closest('th.row-header') !== null) {
      event.preventDefault();
      this.selectScreenRow(row, event.shiftKey);
      this.screen.focusActive();
      return;
    }
    const position = this.screen.positionOf(target);
    if (position === null) {
      return;
    }
    if (event.shiftKey) {
      event.preventDefault();
    }
    this.selection.moveTo(position, event.shiftKey);
    // The peek button opens on click (see `onClick`); pressing it is not the start of a drag.
    if (target.closest('button.peek') !== null) {
      event.preventDefault();
      return;
    }
    this.dragging = true;
    this.screen.focusActive();
  }

  private onMouseOver(event: MouseEvent): void {
    if (!this.dragging || event.buttons !== 1) {
      return;
    }
    const position = this.screen.positionOf(event.target as Element);
    if (position !== null) {
      this.selection.moveTo(position, true);
    }
  }

  /**
   * Right-click: a header gets the column menu; a cell (or a row header) the cell menu, after selecting it
   * when it lies outside the selection. Anywhere else keeps the app-wide default (no menu).
   */
  private onContextMenu(event: MouseEvent): void {
    const target = event.target as Element;
    const at = { x: event.clientX, y: event.clientY };
    const column = this.screen.headerColumnOf(target);
    if (column !== null) {
      event.preventDefault();
      this.popupHeaderMenu(column, at);
      return;
    }
    const row = this.screen.rowOf(target);
    if (row === null) {
      return;
    }
    const position = this.screen.positionOf(target);
    if (position !== null) {
      this.selectForMenu(position);
    } else if (target.closest('th.row-header') !== null) {
      this.selectRowForMenu(row);
    } else {
      return;
    }
    event.preventDefault();
    this.screen.focusActive();
    this.popupCellMenu(at);
  }

  private endDrag(): void {
    this.dragging = false;
  }

  /**
   * The peek button opens the row its cell points at. On click rather than on press: a popover shown while the
   * button is still pressed would close at once, as the release lands outside it.
   */
  private onClick(event: MouseEvent): void {
    const target = event.target as Element;
    if (event.button !== 0 || target.closest('button.peek') === null) {
      return;
    }
    const position = this.screen.positionOf(target);
    if (position !== null) {
      this.peekAt(position);
    }
  }

  private onDoubleClick(event: MouseEvent): void {
    const target = event.target as Element;
    // A double click on the peek button is two peeks, not an edit.
    if (target.closest('button.peek') !== null) {
      return;
    }
    const position = this.screen.positionOf(target);
    if (position !== null) {
      this.startEdit(position, null);
    }
  }

  /** Focus that lands on another cell (a screen reader, Tab into the grid) makes it the active one. */
  private onFocusIn(event: FocusEvent): void {
    const position = this.screen.positionOf(event.target as Element);
    const active = this.selection.active();
    if (position === null || (active?.row === position.row && active.col === position.col)) {
      return;
    }
    this.selection.moveTo(position);
  }

  private onKeydown(event: KeyboardEvent): void {
    if (
      !(event.target instanceof HTMLTableCellElement) ||
      !event.target.classList.contains('cell')
    ) {
      return;
    }
    if (isMenuKey(event)) {
      event.preventDefault();
      event.stopPropagation();
      this.popupCellMenu(menuAnchor(event.target));
      return;
    }
    const command = gridKeyCommand(event, this.platform);
    if (command === null || !this.run(this.resultCommand(command))) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  /** The Edit menu's Copy (no key event reaches the page then): fills the clipboard event with the TSV. */
  private onCopyEvent(event: ClipboardEvent): void {
    if (this.editing() !== null || event.clipboardData === null) {
      return;
    }
    const text = this.copy.selectionText('tsv', false);
    if (text === null) {
      return;
    }
    event.clipboardData.setData('text/plain', text);
    event.preventDefault();
  }

  private onEditorCommitted(commit: CellEditCommit): void {
    const session = this.editing();
    if (session === null) {
      return;
    }
    if (this.saving()) {
      this.closeEditor();
      return;
    }
    if (commit.kind === 'default') {
      this.buffer.setDefault(session.row, session.col);
    } else {
      this.buffer.setCell(session.row, session.col, commit.cell);
    }
    this.closeEditor();
    this.screen.focusActive();
  }

  private onEditorCancelled(): void {
    this.closeEditor();
    this.screen.focusActive();
  }

  /** A key's command in records and columns of the result: a page becomes a move, and transposed ones turn. */
  private resultCommand(command: GridCommand): GridCommand {
    const screen: GridCommand =
      command.kind === 'page'
        ? {
            kind: 'move',
            rows: command.direction * this.screen.visibleRows(),
            cols: 0,
            extend: command.extend,
          }
        : command;
    return this.transposed() ? transposeCommand(screen) : screen;
  }

  /** Runs a keyboard command; `false` when it did not apply, so the key keeps its default. */
  private run(command: GridCommand): boolean {
    switch (command.kind) {
      case 'move':
        this.moveBy(command.rows, command.cols, command.extend);
        break;
      case 'jump':
        this.jump(command.edge, command.extend);
        break;
      case 'page':
        return false;
      case 'selectAll':
        this.selection.selectAll();
        return true;
      case 'selectRow':
        this.selection.selectRow(this.selection.active()?.row ?? 0, true);
        return true;
      case 'selectColumn':
        this.selection.selectColumn(this.selection.active()?.col ?? 0, true);
        return true;
      case 'collapse':
        this.selection.collapse();
        return true;
      case 'copy':
        this.copy.copySelection('tsv', false);
        return true;
      case 'edit':
        return this.startActiveEdit(null);
      case 'type':
        return this.startActiveEdit(command.text);
      case 'setNull':
        return this.selectionEdits.setNull();
      case 'toggleDelete':
        return this.toggleDeleteSelection();
      case 'findColumn':
        this.findingColumn.set(true);
        return true;
      case 'peek': {
        const active = this.selection.active();
        return active !== null && this.peekAt(active);
      }
    }
    this.screen.focusActive();
    return true;
  }

  /** Moves the active cell, stepping over hidden columns. */
  private moveBy(rows: number, cols: number, extend: boolean): void {
    const active = this.selection.active();
    if (active === null) {
      return;
    }
    const col = cols === 0 ? active.col : this.layout.stepFrom(active.col, cols);
    this.selection.moveTo({ row: active.row + rows, col }, extend);
  }

  private jump(edge: GridEdge, extend: boolean): void {
    const active = this.selection.active();
    if (active === null) {
      return;
    }
    const last = { row: this.buffer.rowCount() - 1, col: this.columns().length - 1 };
    const target = edgePosition(edge, active, last);
    const direction = target.col < active.col ? 1 : -1;
    const col =
      target.col === active.col ? target.col : this.layout.visibleFrom(target.col, direction);
    this.selection.moveTo({ row: target.row, col }, extend);
  }

  /** A click on a header in the top row: a column of the result, or a record when transposed. */
  private selectScreenColumn(index: number, extend: boolean): void {
    if (this.transposed()) {
      this.selection.selectRow(index, extend);
      return;
    }
    this.selection.selectColumn(index, extend);
  }

  /** A click on a header in the first column: a record, or a column of the result when transposed. */
  private selectScreenRow(index: number, extend: boolean): void {
    if (this.transposed()) {
      this.selection.selectColumn(index, extend);
      return;
    }
    this.selection.selectRow(index, extend);
  }

  /** A right-click on a cell outside the selection selects that cell first. */
  private selectForMenu(position: CellPosition): void {
    const range = this.selection.range();
    const inside =
      range !== null &&
      position.row >= range.top &&
      position.row <= range.bottom &&
      position.col >= range.left &&
      position.col <= range.right;
    if (!inside) {
      this.selection.moveTo(position);
    }
  }

  /** A right-click on a row header outside the selection selects that whole row (or column, transposed). */
  private selectRowForMenu(index: number): void {
    const range = this.selection.range();
    const inside = this.transposed()
      ? range !== null && index >= range.left && index <= range.right
      : range !== null && index >= range.top && index <= range.bottom;
    if (!inside) {
      this.selectScreenRow(index, false);
    }
  }

  private popupCellMenu(at: { x: number; y: number }): void {
    const range = this.selection.range();
    if (range === null) {
      return;
    }
    void this.menus.popup([...this.cellItems(range), ...this.referenceItems()], at);
  }

  /** Open Referenced Row and Show Referencing Rows for the active cell's row, when the grid knows them. */
  private referenceItems(): NativeMenuItem[] {
    const references = this.references();
    const active = this.selection.active();
    if (references === null || active === null) {
      return [];
    }
    return referenceMenuItems(
      references,
      { values: this.rowValues(active.row), col: active.col },
      (request) => this.openRows.emit(request),
    );
  }

  /** The values of a record as the grid shows them, unsaved edits included. */
  private rowValues(row: number): GridValue[] {
    return this.columns().map((_, col) => this.buffer.valueAt(row, col));
  }

  /** Peeks at the row the cell's foreign key points at; `false` when the cell holds none, or a NULL. */
  private peekAt(position: CellPosition): boolean {
    const element = this.screen.cellElement(position);
    if (element === undefined) {
      return false;
    }
    return this.peek.open(this.references(), this.rowValues(position.row), position.col, element);
  }

  private onPeekClosed(): void {
    this.peek.close();
    this.screen.focusActive();
  }

  private cellItems(range: CellRange): NativeMenuItem[] {
    return cellMenuItems(
      {
        editable: this.canChange(),
        canCopyAsInsert: this.sqlPreview() !== null,
        selectedRows: range.bottom - range.top + 1,
        canSetNull: this.selectionEdits.canSetNull(range),
        canSetDefault: this.selectionEdits.canSetDefault(range),
      },
      {
        copy: () => this.copy.copySelection('tsv', false),
        copyWithHeaders: () => this.copy.copySelection('tsv', true),
        copyAsCsv: () => this.copy.copySelection('csv', false),
        copyAsInsert: () => void this.copy.copyAsInsert(),
        setNull: () => void this.selectionEdits.setNull(),
        setDefault: () => void this.selectionEdits.setDefault(),
        deleteRows: () => void this.toggleDeleteSelection(),
      },
    );
  }

  private popupHeaderMenu(col: number, at: { x: number; y: number }): void {
    const column = this.columns()[col];
    if (column === undefined) {
      return;
    }
    void this.menus.popup(
      headerMenuItems(
        {
          column: column.name,
          sort: this.sort(),
          sortEnabled: this.sortHint() === null,
          canHide: this.layout.canHide(col),
          hasHidden: this.layout.hasHidden(),
          canPin: !this.transposed(),
          pinned: !this.transposed() && this.layout.pinned()[col] === true,
        },
        {
          copyName: () => this.copy.copyText(column.name),
          sortBy: (sort) => this.sortChange.emit(sort),
          hide: () => this.hideColumn(col),
          showAll: () => this.layout.showAll(),
          pin: () => this.layout.pin(col),
          unpin: () => this.layout.unpin(col),
          findColumn: () => this.findingColumn.set(true),
        },
      ),
      at,
    );
  }

  /** Hides a column; the active cell, if it was there, moves to the next column shown. */
  private hideColumn(col: number): void {
    this.layout.hide(col);
    const active = this.selection.active();
    if (active?.col === col) {
      this.selection.moveTo({ row: active.row, col: this.layout.visibleFrom(col, 1) });
    }
  }

  /** The finder's matches: marks them and scrolls the current one into view (a hidden one has no place). */
  private onColumnFound(find: ColumnFind): void {
    this.columnFind.set(find);
    if (find.current === null) {
      return;
    }
    this.screen.revealColumn(find.current);
  }

  /** The finder's choice: shows the column if it was hidden and moves the active cell to it. */
  private onColumnChosen(col: number): void {
    this.findingColumn.set(false);
    this.layout.show(col);
    this.selection.moveTo({ row: this.selection.active()?.row ?? 0, col });
    afterNextRender(() => this.screen.focusActive(), { injector: this.injector });
  }

  private onFinderClosed(reason: 'escape' | 'blur'): void {
    if (!this.findingColumn()) {
      return;
    }
    this.findingColumn.set(false);
    if (reason === 'escape') {
      afterNextRender(() => this.screen.focusActive(), { injector: this.injector });
    }
  }

  private startActiveEdit(text: string | null): boolean {
    const active = this.selection.active();
    return active !== null && this.startEdit(active, text);
  }

  /** Opens the editor on a cell; `typed` replaces the value (typing into a cell), `null` keeps it. */
  private startEdit(position: CellPosition, typed: string | null): boolean {
    const column = this.columns()[position.col];
    const element = this.screen.cellElement(position);
    if (column === undefined || element === undefined) {
      return false;
    }
    const session = editSessionFor(
      this.buffer,
      position,
      column,
      typed,
      this.canChange(),
      this.engine(),
    );
    if (session === null) {
      return false;
    }
    this.selection.moveTo(position);
    this.editorAnchor.moveTo(element);
    this.editing.set(session);
    return true;
  }

  private closeEditor(): void {
    this.editing.set(null);
    this.editorAnchor.moveTo(undefined);
  }

  /** Marks the selected rows for delete, or unmarks them, and keeps focus on the grid. */
  private toggleDeleteSelection(): boolean {
    if (!this.selectionEdits.toggleDelete()) {
      return false;
    }
    this.screen.focusActive();
    return true;
  }
}
