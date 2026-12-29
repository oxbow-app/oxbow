import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { Row } from '@core/ipc/common/row';
import { SortKey } from '@core/ipc/common/sort-key';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { ResultsGridComponent } from '@results/grid/results-grid.component';
import { makeColumn } from '@core/ipc/testing/make-column';

const int = (value: number | string): Cell => ({ type: 'int', value });
const text = (value: string): Cell => ({ type: 'text', value });
const NULL: Cell = { type: 'null' };

const COLUMNS: ColumnMeta[] = [
  makeColumn('id', 'int8', { isPrimaryKey: true, nullable: false }),
  makeColumn('name', 'text'),
  makeColumn('active', 'bool'),
  makeColumn('note', 'text'),
];
const ROWS: Row[] = [
  [int(1), text('Lucía'), { type: 'bool', value: true }, NULL],
  [int('9007199254740993'), text('Mateo'), { type: 'bool', value: false }, text('vip')],
  [int(3), text('Valentina'), NULL, text('')],
];

describe('ResultsGridComponent', () => {
  let fixture: ComponentFixture<ResultsGridComponent>;
  let element: HTMLElement;
  let copied: string[];
  let saved: PendingChange[][];
  let sorts: SortKey[][];
  const popup = vi.fn<
    (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
  >(async () => undefined);

  async function render(
    inputs: Partial<{
      editable: boolean;
      rowOffset: number;
      rows: Row[];
      sort: SortKey[] | null;
    }> = {},
  ) {
    copied = [];
    saved = [];
    popup.mockClear();
    TestBed.configureTestingModule({
      providers: [
        { provide: NativeMenuIpcService, useValue: { popup } },
        {
          provide: CLIPBOARD,
          useValue: (value: string) => (copied.push(value), Promise.resolve()),
        },
      ],
    });
    fixture = TestBed.createComponent(ResultsGridComponent);
    fixture.componentRef.setInput('columns', COLUMNS);
    fixture.componentRef.setInput('rows', inputs.rows ?? ROWS);
    fixture.componentRef.setInput('keyColumns', ['id']);
    fixture.componentRef.setInput('editable', inputs.editable ?? false);
    fixture.componentRef.setInput('rowOffset', inputs.rowOffset ?? 0);
    fixture.componentRef.setInput('sort', inputs.sort ?? null);
    fixture.componentInstance.save.subscribe((changes) => saved.push(changes));
    sorts = [];
    fixture.componentInstance.sortChange.subscribe((sort) => sorts.push(sort));
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  }

  const cell = (row: number, col: number) =>
    element.querySelector<HTMLTableCellElement>(
      `tbody tr[data-row="${row}"] td[data-col="${col}"]`,
    )!;
  const bodyRows = () => [...element.querySelectorAll<HTMLTableRowElement>('tbody tr')];
  const selectedCells = () =>
    [...element.querySelectorAll('tbody td[aria-selected="true"]')].map(
      (td) => `${td.closest('tr')!.getAttribute('data-row')}:${td.getAttribute('data-col')}`,
    );
  const activeCell = () => element.querySelector('tbody td.active');

  async function press(target: Element, key: string, init: KeyboardEventInit = {}) {
    target.dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }),
    );
    await fixture.whenStable();
  }

  async function mouse(type: string, target: Element, init: MouseEventInit = {}) {
    target.dispatchEvent(
      new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: 1, ...init }),
    );
    await fixture.whenStable();
  }

  const popover = () => element.querySelector('app-cell-editor-popover');
  const editorField = () =>
    element.querySelector<HTMLTextAreaElement>('app-cell-editor-popover .field');
  const button = (label: string) =>
    popover()!.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
  /** Picks a view of the value in the cell editor (Tree, Text, Image, Hex). */
  async function showView(label: string) {
    const segment = [...popover()!.querySelectorAll('.views label')].find(
      (candidate) => candidate.textContent!.trim() === label,
    );
    segment!.querySelector<HTMLInputElement>('input')!.click();
    await fixture.whenStable();
  }

  describe('rendering', () => {
    beforeEach(() => render({ rowOffset: 100 }));

    it('renders a header with names, faint type names and a key on primary keys', () => {
      const headers = [...element.querySelectorAll('thead th.column')];
      expect(headers.map((th) => th.querySelector('.name')!.textContent)).toEqual([
        'id',
        'name',
        'active',
        'note',
      ]);
      expect(headers.map((th) => th.querySelector('.type')!.textContent)).toEqual([
        'int8',
        'text',
        'bool',
        'text',
      ]);
      expect(headers[0].querySelector('svg.key')).not.toBeNull();
      expect(headers[1].querySelector('svg.key')).toBeNull();
    });

    it('numbers rows from the page offset', () => {
      expect(bodyRows().map((tr) => tr.querySelector('th')!.textContent!.trim())).toEqual([
        '101',
        '102',
        '103',
      ]);
    });

    it('renders every value with its tone', () => {
      expect(cell(0, 0).textContent).toBe('1');
      expect(cell(0, 0).dataset['tone']).toBe('number');
      expect(cell(1, 0).textContent).toBe('9007199254740993');
      expect(cell(0, 2).dataset['tone']).toBe('bool');
      expect(cell(0, 3).textContent).toBe('NULL');
      expect(cell(0, 3).dataset['tone']).toBe('null');
      expect(cell(2, 3).textContent).toBe('');
      expect(cell(2, 3).dataset['tone']).toBe('text');
    });

    it('exposes an ARIA grid with one tabbable cell', () => {
      const table = element.querySelector('table')!;
      expect(table.getAttribute('role')).toBe('grid');
      expect(table.getAttribute('aria-rowcount')).toBe('4');
      expect(table.getAttribute('aria-colcount')).toBe('5');
      expect(table.getAttribute('aria-readonly')).toBe('true');
      expect(element.querySelectorAll('tbody td[tabindex="0"]').length).toBe(1);
      expect(cell(0, 0).getAttribute('tabindex')).toBe('0');
    });

    it('shows an empty state without rows', async () => {
      fixture.componentRef.setInput('rows', []);
      await fixture.whenStable();
      expect(element.querySelector('.empty')!.textContent).toContain('No rows');
    });

    it('holds the empty state back while the rows are loading', async () => {
      fixture.componentRef.setInput('rows', []);
      fixture.componentRef.setInput('loading', true);
      await fixture.whenStable();
      expect(element.querySelector('.empty')).toBeNull();
    });

    it('resizes a column by dragging its header edge', async () => {
      const handle = element.querySelectorAll('thead .resize')[1];
      const col = () => element.querySelectorAll<HTMLTableColElement>('colgroup col')[2];
      const before = parseInt(col().style.width, 10);
      handle.dispatchEvent(
        new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 100 }),
      );
      handle.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: 160 }));
      handle.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientX: 160 }));
      await fixture.whenStable();
      expect(parseInt(col().style.width, 10)).toBe(before + 60);
      handle.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: 400 }));
      await fixture.whenStable();
      expect(parseInt(col().style.width, 10)).toBe(before + 60);
    });
  });

  describe('a new result', () => {
    const widthOfName = () =>
      parseInt(element.querySelectorAll<HTMLTableColElement>('colgroup col')[2].style.width, 10);

    async function dragNameWider(): Promise<number> {
      const handle = element.querySelectorAll('thead .resize')[1];
      const before = widthOfName();
      handle.dispatchEvent(
        new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 100 }),
      );
      handle.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: 160 }));
      handle.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientX: 160 }));
      await fixture.whenStable();
      return before + 60;
    }

    beforeEach(async () => render());

    it('keeps the dragged column widths when the same columns come back with other rows', async () => {
      const dragged = await dragNameWider();

      fixture.componentRef.setInput(
        'columns',
        COLUMNS.map((column) => ({ ...column })),
      );
      fixture.componentRef.setInput('rows', [ROWS[2]]);
      await fixture.whenStable();

      expect(widthOfName()).toBe(dragged);
    });

    it('starts the widths over when the columns differ', async () => {
      const dragged = await dragNameWider();

      fixture.componentRef.setInput('columns', [COLUMNS[0], makeColumn('name', 'varchar')]);
      fixture.componentRef.setInput('rows', [[int(1), text('x')]]);
      await fixture.whenStable();

      expect(widthOfName()).not.toBe(dragged);
    });

    it('scrolls back to the top on request', () => {
      const scroller = element.querySelector<HTMLElement>('.grid')!;
      const scrollTo = vi.fn();
      scroller.scrollTo = scrollTo;

      fixture.componentInstance.scrollToTop();

      expect(scrollTo).toHaveBeenCalledWith({ top: 0, left: 0 });
    });
  });

  describe('sorting', () => {
    const sortButton = (col: number) =>
      element
        .querySelectorAll('thead th.column')
        [col].querySelector<HTMLButtonElement>('button.sort');

    it('has no sort buttons unless the owner can sort', async () => {
      await render();

      expect(sortButton(0)).toBeNull();
      expect(element.querySelector('thead th.column')!.hasAttribute('aria-sort')).toBe(false);
    });

    it('shows the sort on the headers and asks for the next one on click', async () => {
      await render({
        sort: [
          { column: 'name', direction: 'desc' },
          { column: 'id', direction: 'asc' },
        ],
      });
      const headers = [...element.querySelectorAll('thead th.column')];

      expect(headers.map((th) => th.getAttribute('aria-sort'))).toEqual([
        'ascending',
        'descending',
        'none',
        'none',
      ]);
      expect(sortButton(1)!.querySelector('.rank')!.textContent).toBe('1');
      expect(sortButton(0)!.querySelector('.rank')!.textContent).toBe('2');

      sortButton(2)!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      sortButton(2)!.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey: true }));

      expect(sorts).toEqual([
        [{ column: 'active', direction: 'asc' }],
        [
          { column: 'name', direction: 'desc' },
          { column: 'id', direction: 'asc' },
          { column: 'active', direction: 'asc' },
        ],
      ]);
    });

    it('does not select the column when the sort button is pressed', async () => {
      await render({ sort: [] });

      const before = selectedCells();

      await mouse('mousedown', sortButton(1)!);

      expect(selectedCells()).toEqual(before);
      expect(element.querySelectorAll('thead th.column')[1].getAttribute('aria-selected')).not.toBe(
        'true',
      );
    });

    it('disables sorting while edits are pending', async () => {
      await render({ sort: [], editable: true });
      fixture.componentInstance.buffer.toggleDeleted([0]);
      await fixture.whenStable();

      sortButton(1)!.click();

      expect(sortButton(1)!.disabled).toBe(true);
      expect(sorts).toEqual([]);
    });

    it('disables sorting and says why while the owner cannot sort', async () => {
      await render({ sort: [] });
      fixture.componentRef.setInput(
        'sortBlocked',
        'Sorting is available once the rows have loaded',
      );
      await fixture.whenStable();

      sortButton(1)!.click();

      expect(sortButton(1)!.disabled).toBe(true);
      expect(sortButton(1)!.title).toBe('Sorting is available once the rows have loaded');
      expect(sorts).toEqual([]);
    });
  });

  describe('keyboard and selection', () => {
    beforeEach(() => render());

    it('moves the active cell and focus with the arrows', async () => {
      cell(0, 0).focus();
      await press(cell(0, 0), 'ArrowDown');
      await press(cell(1, 0), 'ArrowRight');
      expect(activeCell()).toBe(cell(1, 1));
      expect(document.activeElement).toBe(cell(1, 1));
      expect(cell(1, 1).getAttribute('tabindex')).toBe('0');
      expect(cell(0, 0).getAttribute('tabindex')).toBe('-1');
    });

    it('makes a cell that receives focus the active one', async () => {
      cell(2, 1).focus();
      await fixture.whenStable();
      expect(activeCell()).toBe(cell(2, 1));
    });

    it('extends a range with shift and arrows', async () => {
      await press(cell(0, 0), 'ArrowDown', { shiftKey: true });
      await press(cell(1, 0), 'ArrowRight', { shiftKey: true });
      expect(selectedCells()).toEqual(['0:0', '0:1', '1:0', '1:1']);
    });

    it('jumps to the edges with ⌘ and the arrows, and to the corners with Home and End', async () => {
      await press(cell(0, 0), 'ArrowRight', { metaKey: true });
      expect(activeCell()).toBe(cell(0, 3));
      await press(cell(0, 3), 'ArrowDown', { metaKey: true });
      expect(activeCell()).toBe(cell(2, 3));
      await press(cell(2, 3), 'Home', { ctrlKey: true });
      expect(activeCell()).toBe(cell(0, 0));
    });

    it('selects a cell on click and a range on shift-click', async () => {
      await mouse('mousedown', cell(1, 1));
      expect(selectedCells()).toEqual(['1:1']);
      await mouse('mousedown', cell(2, 2), { shiftKey: true });
      expect(selectedCells()).toEqual(['1:1', '1:2', '2:1', '2:2']);
    });

    it('selects a range by dragging', async () => {
      await mouse('mousedown', cell(0, 1));
      await mouse('mouseover', cell(1, 2));
      expect(selectedCells()).toEqual(['0:1', '0:2', '1:1', '1:2']);
      document.dispatchEvent(new MouseEvent('mouseup'));
      await mouse('mouseover', cell(2, 3), { buttons: 0 });
      expect(selectedCells()).toEqual(['0:1', '0:2', '1:1', '1:2']);
    });

    it('selects a whole row from its number and a whole column from its header', async () => {
      await mouse('mousedown', bodyRows()[1].querySelector('th')!);
      expect(selectedCells()).toEqual(['1:0', '1:1', '1:2', '1:3']);
      expect(bodyRows()[1].querySelector('th')!.classList).toContain('selected');

      await mouse('mousedown', element.querySelectorAll('thead th.column')[2]);
      expect(selectedCells()).toEqual(['0:2', '1:2', '2:2']);
      expect(element.querySelectorAll('thead th.column')[2].getAttribute('aria-selected')).toBe(
        'true',
      );
    });

    it('selects the row with ⇧Space, the column with ⌃Space, and everything with ⌘A', async () => {
      await mouse('mousedown', cell(1, 1));
      await press(cell(1, 1), ' ', { shiftKey: true });
      expect(selectedCells().length).toBe(4);
      await press(cell(1, 1), ' ', { ctrlKey: true });
      expect(selectedCells()).toEqual(['0:1', '1:1', '2:1']);
      await press(cell(1, 1), 'a', { metaKey: true });
      expect(selectedCells().length).toBe(12);
      await press(cell(1, 1), 'Escape');
      expect(selectedCells()).toEqual(['1:1']);
    });

    it('copies the selection as TSV with ⌘C', async () => {
      await mouse('mousedown', cell(0, 1));
      await mouse('mousedown', cell(1, 3), { shiftKey: true });
      await press(cell(1, 3), 'c', { metaKey: true });
      expect(copied).toEqual(['Lucía\ttrue\tNULL\nMateo\tfalse\tvip']);
    });

    it('fills the clipboard on the Edit menu’s Copy', async () => {
      await mouse('mousedown', cell(1, 0));
      const data = new Map<string, string>();
      const event = new Event('copy', { bubbles: true, cancelable: true }) as ClipboardEvent;
      Object.defineProperty(event, 'clipboardData', {
        value: { setData: (type: string, value: string) => data.set(type, value) },
      });
      cell(1, 0).dispatchEvent(event);
      expect(data.get('text/plain')).toBe('9007199254740993');
      expect(event.defaultPrevented).toBe(true);
    });

    it('opens the editor read-only, with Copy and without Apply', async () => {
      await press(cell(0, 1), 'x');
      expect(popover()).toBeNull();
      await mouse('dblclick', cell(0, 1));
      expect(editorField()!.readOnly).toBe(true);
      expect(editorField()!.value).toBe('Lucía');
      expect(popover()!.querySelector('.apply')).toBeNull();
      expect(popover()!.querySelector('[aria-label="View SQL"]')).toBeNull();
      expect(popover()!.querySelector('[aria-label="More"]')).toBeNull();
      expect(popover()!.querySelector('.hint')!.textContent).toBe('Read-only');
      await press(editorField()!, 'Enter', { metaKey: true });
      expect(popover()).not.toBeNull();
      await press(editorField()!, 'Escape');
      expect(popover()).toBeNull();

      await press(cell(0, 1), 'Backspace', { metaKey: true });
      expect(element.querySelector('tbody tr.deleted')).toBeNull();
      expect(element.querySelector('.add-row')).toBeNull();
    });

    it('copies the raw value, or NULL, and confirms with a check in place of the icon', async () => {
      await mouse('dblclick', cell(0, 3));
      button('Copy Value').click();
      await fixture.whenStable();
      expect(copied).toEqual(['NULL']);
      expect(button('Copied').querySelector('svg[lucideCheck]')).not.toBeNull();
      await press(editorField()!, 'Escape');
      await mouse('dblclick', cell(1, 0));
      button('Copy Value').click();
      await fixture.whenStable();
      expect(copied).toEqual(['NULL', '9007199254740993']);
    });
  });

  describe('context menu', () => {
    const rightClick = async (target: Element) => {
      target.dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 5, clientY: 6 }),
      );
      await fixture.whenStable();
    };
    const labels = () =>
      popup.mock.lastCall![0].map((item) => (item.kind === 'item' ? item.text : '-'));
    const choose = async (text: string) => {
      const item = popup.mock.lastCall![0].find(
        (candidate) => candidate.kind === 'item' && candidate.text === text,
      );
      if (item?.kind === 'item') {
        item.choose();
      }
      await fixture.whenStable();
    };

    it('selects a cell outside the selection first, and keeps a selection it lands in', async () => {
      await render();
      await mouse('mousedown', cell(0, 1));
      await mouse('mousedown', cell(1, 2), { shiftKey: true });
      await rightClick(cell(1, 1));
      expect(selectedCells().length).toBe(4);
      expect(popup.mock.lastCall![1]).toEqual({ x: 5, y: 6 });

      await rightClick(cell(2, 3));
      expect(selectedCells()).toEqual(['2:3']);
    });

    it('opens the cell menu with ⇧F10 or the ContextMenu key on the focused cell', async () => {
      await render();
      await mouse('mousedown', cell(1, 2));
      for (const init of [{ key: 'F10', shiftKey: true }, { key: 'ContextMenu' }]) {
        popup.mockClear();
        const key = new KeyboardEvent('keydown', { ...init, bubbles: true, cancelable: true });
        cell(1, 2).dispatchEvent(key);
        await fixture.whenStable();

        expect(key.defaultPrevented).toBe(true);
        expect(labels()).toEqual(['Copy', 'Copy with Headers', 'Copy as CSV']);
        expect(popup.mock.lastCall![1]).toEqual({ x: expect.any(Number), y: expect.any(Number) });
      }
    });

    it('only copies in a read-only grid, in three formats', async () => {
      await render();
      await mouse('mousedown', cell(0, 1));
      await mouse('mousedown', cell(1, 3), { shiftKey: true });
      await rightClick(cell(0, 1));
      expect(labels()).toEqual(['Copy', 'Copy with Headers', 'Copy as CSV']);

      await choose('Copy');
      await choose('Copy with Headers');
      await choose('Copy as CSV');
      expect(copied).toEqual([
        'Lucía\ttrue\tNULL\nMateo\tfalse\tvip',
        'name\tactive\tnote\nLucía\ttrue\tNULL\nMateo\tfalse\tvip',
        'Lucía,true,\nMateo,false,vip',
      ]);
    });

    it('copies the selection as INSERT statements written by the table preview', async () => {
      await render();
      const preview = vi.fn(async (changes: PendingChange[]) =>
        changes.map((change, index) => ({
          sql: '',
          params: [],
          rendered: `INSERT ${index} ${JSON.stringify(change)}`,
        })),
      );
      fixture.componentRef.setInput('sqlPreview', { engine: 'postgres', preview });
      await fixture.whenStable();
      await mouse('mousedown', cell(0, 1));
      await mouse('mousedown', cell(1, 2), { shiftKey: true });
      await rightClick(cell(0, 1));
      expect(labels()).toEqual(['Copy', 'Copy with Headers', 'Copy as CSV', 'Copy as INSERT']);

      await choose('Copy as INSERT');
      await vi.waitFor(() => expect(copied).toHaveLength(1));

      const changes = preview.mock.lastCall![0];
      expect(
        changes.map((change) => change.kind === 'insert' && change.values.map(([name]) => name)),
      ).toEqual([
        ['name', 'active'],
        ['name', 'active'],
      ]);
      expect(copied[0].split('\n')).toEqual([
        `INSERT 0 ${JSON.stringify(changes[0])};`,
        `INSERT 1 ${JSON.stringify(changes[1])};`,
      ]);
    });

    it('offers the edit commands in an editable grid and runs them on the selection', async () => {
      await render({ editable: true });
      await rightClick(cell(1, 1));
      expect(labels()).toEqual([
        'Copy',
        'Copy with Headers',
        'Copy as CSV',
        '-',
        'Set to NULL',
        'Set to Default',
        '-',
        'Delete Row',
      ]);
      const setDefault = popup.mock.lastCall![0].find(
        (item) => item.kind === 'item' && item.text === 'Set to Default',
      );
      expect(setDefault).toMatchObject({ enabled: true });

      await choose('Set to NULL');
      expect(cell(1, 1).textContent).toBe('NULL');
      await choose('Delete Row');
      expect(bodyRows()[1].classList).toContain('deleted');
    });

    it('enables Set to Default on an inserted row', async () => {
      await render({ editable: true });
      (element.querySelector('.add-row') as HTMLButtonElement).click();
      await fixture.whenStable();
      await rightClick(cell(3, 1));
      await choose('Set to Default');
      expect(cell(3, 1).textContent).toBe('DEFAULT');
    });

    it('copies the column name from a header', async () => {
      await render();
      await rightClick(element.querySelectorAll('thead th.column')[1]);
      expect(labels()).toEqual([
        'Copy Column Name',
        '-',
        'Hide Column',
        'Show All Columns',
        'Pin Column',
        '-',
        'Find Column…',
      ]);
      await choose('Copy Column Name');
      expect(copied).toEqual(['name']);
    });

    it('sorts from a header where the grid can sort', async () => {
      await render({ sort: [] });
      await rightClick(element.querySelectorAll('thead th.column')[1]);
      expect(labels()).toEqual([
        'Copy Column Name',
        '-',
        'Sort Ascending',
        'Sort Descending',
        'Clear Sort',
        '-',
        'Hide Column',
        'Show All Columns',
        'Pin Column',
        '-',
        'Find Column…',
      ]);
      await choose('Sort Descending');
      expect(sorts).toEqual([[{ column: 'name', direction: 'desc' }]]);
    });

    describe('column layout', () => {
      const headers = () => [...element.querySelectorAll<HTMLElement>('thead th.column')];
      const hiddenNames = () =>
        headers()
          .filter((th) => th.classList.contains('hidden'))
          .map((th) => th.querySelector('.name')!.textContent);
      const finderStatus = () =>
        element.querySelector('app-column-finder .status')!.textContent!.trim();

      async function typeInFinder(field: HTMLInputElement, value: string) {
        field.value = value;
        field.dispatchEvent(new Event('input', { bubbles: true }));
        await fixture.whenStable();
      }

      it('hides a column, skips it with the arrows and shows them all again', async () => {
        await render();
        await rightClick(headers()[1]);
        await choose('Hide Column');

        expect(hiddenNames()).toEqual(['name']);
        expect(cell(0, 1).classList).toContain('hidden');
        expect(fixture.componentInstance.columnLayout().hidden).toEqual(['name']);
        await mouse('mousedown', cell(0, 0));
        await press(cell(0, 0), 'ArrowRight');
        expect(activeCell()).toBe(cell(0, 2));

        await rightClick(headers()[0]);
        await choose('Show All Columns');
        expect(hiddenNames()).toEqual([]);
      });

      it('never hides the last column shown', async () => {
        await render();
        fixture.componentInstance.columnLayout.set({
          hidden: ['id', 'name', 'active'],
          pinned: [],
        });
        await fixture.whenStable();
        await rightClick(headers()[3]);

        expect(
          popup.mock.lastCall![0].find(
            (item) => item.kind === 'item' && item.text === 'Hide Column',
          ),
        ).toMatchObject({ enabled: false });
      });

      it('pins only the chosen columns, each after the ones pinned before it, and unpins one', async () => {
        await render();
        await rightClick(headers()[2]);
        await choose('Pin Column');

        expect(headers().map((th) => th.classList.contains('pinned'))).toEqual([
          false,
          false,
          true,
          false,
        ]);
        expect(cell(2, 2).style.insetInlineStart).toBe('calc(var(--lead-width) + 0px)');

        await rightClick(headers()[0]);
        await choose('Pin Column');
        expect(headers().map((th) => th.classList.contains('pinned'))).toEqual([
          true,
          false,
          true,
          false,
        ]);
        expect(cell(2, 2).classList).toContain('last-pinned');
        expect(cell(2, 2).style.insetInlineStart).not.toBe('calc(var(--lead-width) + 0px)');

        await rightClick(headers()[2]);
        expect(labels()).toContain('Unpin Column');
        await choose('Unpin Column');
        expect(headers().map((th) => th.classList.contains('pinned'))).toEqual([
          true,
          false,
          false,
          false,
        ]);
      });

      it('finds a column with ⌘J as it is typed and goes to it with Esc, showing it when hidden', async () => {
        await render();
        fixture.componentInstance.columnLayout.set({ hidden: ['note'], pinned: [] });
        await mouse('mousedown', cell(1, 0));
        await press(cell(1, 0), 'j', { metaKey: true });
        const field = element.querySelector<HTMLInputElement>('app-column-finder input')!;
        expect(field).not.toBeNull();

        await typeInFinder(field, 'no');
        expect(finderStatus()).toBe('1 of 1 · Hidden');
        await press(field, 'Escape');

        expect(element.querySelector('app-column-finder')).toBeNull();
        expect(hiddenNames()).toEqual([]);
        expect(activeCell()).toBe(cell(1, 3));
      });

      it('marks the matches and steps through them with Enter and Shift+Enter', async () => {
        await render();
        await mouse('mousedown', cell(0, 0));
        await press(cell(0, 0), 'j', { metaKey: true });
        const field = element.querySelector<HTMLInputElement>('app-column-finder input')!;

        await typeInFinder(field, 'n');
        const marked = (name: string) => headers().map((th) => th.classList.contains(name));
        expect(marked('find-match')).toEqual([false, true, false, true]);
        expect(marked('find-current')).toEqual([false, true, false, false]);

        await press(field, 'Enter');
        expect(marked('find-current')).toEqual([false, false, false, true]);
        expect(finderStatus()).toBe('2 of 2');
        await press(field, 'Enter', { shiftKey: true });
        expect(marked('find-current')).toEqual([false, true, false, false]);
      });

      it('closes the finder with Esc when nothing matches, leaving the active cell', async () => {
        await render();
        await mouse('mousedown', cell(0, 2));
        await press(cell(0, 2), 'j', { metaKey: true });
        const field = element.querySelector<HTMLInputElement>('app-column-finder input')!;
        await typeInFinder(field, 'zzz');
        expect(finderStatus()).toBe('No matches');
        await press(field, 'Escape');

        expect(element.querySelector('app-column-finder')).toBeNull();
        expect(headers().some((th) => th.classList.contains('find-match'))).toBe(false);
        expect(activeCell()).toBe(cell(0, 2));
      });
    });
  });

  describe('editing', () => {
    let previewed: PendingChange[][];

    beforeEach(async () => {
      await render({ editable: true });
      previewed = [];
      fixture.componentRef.setInput('sqlPreview', {
        engine: 'postgres',
        preview: (changes: PendingChange[]) => {
          previewed.push(changes);
          return Promise.resolve(
            changes.map((change, i) => ({
              sql: '',
              params: [],
              rendered: `-- ${change.kind} ${i}`,
            })),
          );
        },
      });
      await fixture.whenStable();
    });

    async function type(value: string) {
      const field = editorField()!;
      field.value = value;
      field.dispatchEvent(new Event('input', { bubbles: true }));
      await fixture.whenStable();
    }

    async function commit(value: string) {
      await type(value);
      await press(editorField()!, 'Enter', { metaKey: true });
    }

    it('opens a popover with the column and its type on ↵, and commits with ⌘↵', async () => {
      await mouse('mousedown', cell(0, 1));
      await press(cell(0, 1), 'Enter');
      const field = editorField()!;
      expect(field.tagName).toBe('TEXTAREA');
      expect(field.value).toBe('Lucía');
      expect(popover()!.querySelector('.name')!.textContent).toBe('name');
      expect(popover()!.querySelector('.type')!.textContent).toBe('text');
      expect(cell(0, 1).style.getPropertyValue('anchor-name')).toMatch(/^--ox-cell-editor-/);
      await commit('Lucía Fernández');
      expect(popover()).toBeNull();
      expect(cell(0, 1).textContent).toBe('Lucía Fernández');
      expect(cell(0, 1).classList).toContain('edited');
      expect(document.activeElement).toBe(cell(0, 1));
      expect(element.querySelector('app-pending-changes-bar .count')!.textContent).toBe(
        '1 row changed',
      );
    });

    it('commits with Apply, and ↵ in text types a newline', async () => {
      await mouse('dblclick', cell(0, 1));
      await type('two\nlines');
      await press(editorField()!, 'Enter');
      expect(popover()).not.toBeNull();
      expect(editorField()!.rows).toBe(2);
      popover()!.querySelector<HTMLButtonElement>('.apply')!.click();
      await fixture.whenStable();
      expect(popover()).toBeNull();
      expect(fixture.componentInstance.buffer.changes()).toEqual([
        {
          kind: 'update',
          key: [['id', int(1)]],
          set: [['name', text('two\nlines')]],
          defaults: [],
        },
      ]);
    });

    it('opens on double-click and by typing, which replaces the value', async () => {
      await mouse('dblclick', cell(1, 3));
      expect(editorField()!.value).toBe('vip');
      await press(editorField()!, 'Escape');
      expect(popover()).toBeNull();
      expect(cell(1, 3).classList).not.toContain('edited');
      expect(cell(1, 3).style.getPropertyValue('anchor-name')).toBe('');

      await press(cell(1, 3), 'x');
      expect(editorField()!.value).toBe('x');
      // What was typed replaces the value, so it applies even though the field still shows what it opened with.
      await press(editorField()!, 'Enter', { metaKey: true });
      expect(popover()).toBeNull();
      expect(cell(1, 3).textContent).toBe('x');
    });

    it('enables Apply once the value changes, and Close cancels', async () => {
      await mouse('dblclick', cell(1, 3));
      const apply = () => popover()!.querySelector<HTMLButtonElement>('.apply')!;
      expect(apply().disabled).toBe(true);
      await type('changed');
      expect(apply().disabled).toBe(false);
      popover()!.querySelector<HTMLButtonElement>('[aria-label="Close"]')!.click();
      await fixture.whenStable();
      expect(popover()).toBeNull();
      expect(cell(1, 3).textContent).toBe('vip');
      expect(fixture.componentInstance.buffer.hasChanges()).toBe(false);
    });

    it('cancels on a click outside', async () => {
      await mouse('dblclick', cell(1, 3));
      await type('changed');
      await mouse('mousedown', popover()!.querySelector('.header')!);
      expect(popover()).not.toBeNull();
      await mouse('mousedown', cell(0, 0));
      expect(popover()).toBeNull();
      expect(cell(1, 3).textContent).toBe('vip');
      expect(fixture.componentInstance.buffer.hasChanges()).toBe(false);
    });

    it('rejects what is not a number, and ↵ commits a number', async () => {
      await mouse('dblclick', cell(0, 0));
      await commit('abc');
      expect(popover()).not.toBeNull();
      expect(popover()!.querySelector('.error')!.textContent).toContain('whole number');
      expect(editorField()!.getAttribute('aria-invalid')).toBe('true');
      await type('42');
      expect(popover()!.querySelector('.error')).toBeNull();
      await press(editorField()!, 'Enter');
      expect(popover()).toBeNull();
      expect(cell(0, 0).textContent).toBe('42');
    });

    it('pretty-prints JSON and checks it before Apply', async () => {
      const json: Cell = { type: 'json', value: '{"tags":["a","b"]}' };
      fixture.componentRef.setInput('rows', [
        [int(1), text('Lucía'), NULL, json],
        ...ROWS.slice(1),
      ]);
      await fixture.whenStable();
      await mouse('dblclick', cell(0, 3));
      await showView('Text');
      expect(editorField()!.value).toBe('{\n  "tags": [\n    "a",\n    "b"\n  ]\n}');
      await press(editorField()!, 'Enter', { metaKey: true });
      expect(popover()).toBeNull();
      expect(fixture.componentInstance.buffer.hasChanges()).toBe(false);

      await mouse('dblclick', cell(0, 3));
      await showView('Text');
      await commit('{"tags": [');
      expect(popover()!.querySelector('.error')!.textContent).toBe('Enter valid JSON.');
      await commit('{"tags": []}');
      expect(popover()).toBeNull();
      expect(fixture.componentInstance.buffer.changes()).toEqual([
        {
          kind: 'update',
          key: [['id', int(1)]],
          set: [['note', { type: 'json', value: '{"tags": []}' }]],
          defaults: [],
        },
      ]);
    });

    it('opens JSON as a tree, with its paths', async () => {
      const json: Cell = { type: 'json', value: '{"tags":["a","b"],"id":7}' };
      fixture.componentRef.setInput('rows', [
        [int(1), text('Lucía'), NULL, json],
        ...ROWS.slice(1),
      ]);
      await fixture.whenStable();
      await mouse('dblclick', cell(0, 3));

      const items = [
        ...popover()!.querySelectorAll<HTMLElement>('app-json-tree [role="treeitem"]'),
      ];
      expect(items.map((item) => item.getAttribute('title'))).toEqual([
        '$',
        '$.tags',
        '$.tags[0]',
        '$.tags[1]',
        '$.id',
      ]);
      expect(editorField()).toBeNull();
    });

    it('opens image bytes as an image, and other bytes as a hex dump', async () => {
      const png: Cell = { type: 'bytes', value: '89504e470d0a1a0a0000000d49484452' };
      const pdf: Cell = { type: 'bytes', value: '255044462d312e37' };
      fixture.componentRef.setInput('rows', [
        [int(1), text('Lucía'), NULL, png],
        [int(2), text('Mateo'), NULL, pdf],
      ]);
      await fixture.whenStable();

      await mouse('dblclick', cell(0, 3));
      const image = popover()!.querySelector<HTMLImageElement>('app-image-preview img')!;
      expect(image.getAttribute('src')).toMatch(/^data:image\/png;base64,iVBORw0KGgo/);
      await press(editorField() ?? popover()!.querySelector('input')!, 'Escape');

      await mouse('dblclick', cell(1, 3));
      expect(popover()!.querySelector('pre.hex')!.textContent).toContain('%PDF-1.7');
    });

    it('uses a true/false/NULL control for nullable booleans', async () => {
      await mouse('dblclick', cell(0, 2));
      const labels = [...popover()!.querySelectorAll('ox-segmented-control label')];
      expect(labels.map((label) => label.textContent!.trim())).toEqual(['true', 'false', 'NULL']);
      const radios = [...popover()!.querySelectorAll<HTMLInputElement>('input[type="radio"]')];
      expect(radios[0].checked).toBe(true);
      radios[2].click();
      await fixture.whenStable();
      popover()!.querySelector<HTMLButtonElement>('.apply')!.click();
      await fixture.whenStable();
      expect(cell(0, 2).textContent).toBe('NULL');
      expect(cell(0, 2).classList).toContain('edited');
    });

    it('sets the value to NULL from the … menu', async () => {
      await mouse('dblclick', cell(1, 1));
      button('More').click();
      await fixture.whenStable();
      const items = [...popover()!.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];
      expect(items.map((item) => item.textContent!.trim())).toEqual([
        'Set to NULL',
        'Set to Default',
      ]);
      items[0].click();
      await fixture.whenStable();
      expect(popover()).toBeNull();
      expect(cell(1, 1).textContent).toBe('NULL');
    });

    it('shows the SQL the edit would run with View SQL', async () => {
      await mouse('dblclick', cell(1, 1));
      button('View SQL').click();
      await fixture.whenStable();
      expect(popover()!.querySelector('app-sql-preview .message')!.textContent).toBe(
        'No change to run.',
      );
      await type('Mateo Rojas');
      await fixture.whenStable();
      expect(previewed).toEqual([
        [
          {
            kind: 'update',
            key: [['id', int('9007199254740993')]],
            set: [['name', text('Mateo Rojas')]],
            defaults: [],
          },
        ],
      ]);
      expect(popover()!.querySelector('app-sql-preview ox-sql-viewer')).not.toBeNull();
      expect(popover()!.querySelector('app-sql-preview .message')).toBeNull();
      expect(fixture.componentInstance.buffer.hasChanges()).toBe(false);
    });

    it('keeps the shown SQL while the SQL for the next keystroke loads', async () => {
      const pending: ((statements: { sql: string; params: []; rendered: string }[]) => void)[] = [];
      fixture.componentRef.setInput('sqlPreview', {
        engine: 'postgres',
        preview: () => new Promise((resolve) => pending.push(resolve)),
      });
      // whenStable() would wait for the preview held back here; render and let promises settle instead.
      const settle = async () => {
        await new Promise((resolve) => setTimeout(resolve));
        fixture.detectChanges();
      };
      const typeHeld = async (value: string) => {
        const field = editorField()!;
        field.value = value;
        field.dispatchEvent(new Event('input', { bubbles: true }));
        await settle();
      };
      await mouse('dblclick', cell(1, 1));
      button('View SQL').click();
      await typeHeld('Mateo R');
      pending.shift()!([{ sql: '', params: [], rendered: '-- first' }]);
      await settle();
      const viewer = popover()!.querySelector('app-sql-preview ox-sql-viewer');
      expect(viewer).not.toBeNull();

      await typeHeld('Mateo Ro');
      // View SQL waits for typing to pause before it asks again.
      expect(pending.length).toBe(0);
      await vi.waitFor(() => expect(pending.length).toBe(1));
      fixture.detectChanges();

      expect(popover()!.querySelector('app-sql-preview ox-sql-viewer')).toBe(viewer);
      expect(popover()!.querySelector('app-sql-preview .message')).toBeNull();
      pending.shift()!([]);
    });

    it('offers Set to Default on an inserted row', async () => {
      (element.querySelector('.add-row') as HTMLButtonElement).click();
      await fixture.whenStable();
      await mouse('dblclick', cell(3, 1));
      expect(editorField()!.placeholder).toBe('DEFAULT');
      await commit('Isidora');
      expect(cell(3, 1).textContent).toBe('Isidora');
      await mouse('dblclick', cell(3, 1));
      button('More').click();
      await fixture.whenStable();
      const items = [...popover()!.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];
      items[1].click();
      await fixture.whenStable();
      expect(cell(3, 1).textContent).toBe('DEFAULT');
    });

    it('sets the selected cells to NULL with ⌫, except in NOT NULL columns', async () => {
      await mouse('mousedown', cell(1, 0));
      await mouse('mousedown', cell(1, 1), { shiftKey: true });
      await press(cell(1, 1), 'Backspace');
      expect(cell(1, 0).textContent).toBe('9007199254740993');
      expect(cell(1, 1).textContent).toBe('NULL');
    });

    it('marks rows for delete with ⌘⌫, opens them read-only, and undoes it', async () => {
      await mouse('mousedown', cell(2, 0));
      await press(cell(2, 0), 'Backspace', { metaKey: true });
      expect(bodyRows()[2].classList).toContain('deleted');
      await mouse('dblclick', cell(2, 1));
      expect(editorField()!.readOnly).toBe(true);
      await press(editorField()!, 'Escape');
      await press(cell(2, 0), 'Backspace', { metaKey: true });
      expect(bodyRows()[2].classList).not.toContain('deleted');
    });

    it('takes no new edits while saving, so the reload after the save cannot drop them', async () => {
      fixture.componentRef.setInput('saving', true);
      await fixture.whenStable();
      await mouse('mousedown', cell(1, 1));
      await press(cell(1, 1), 'Backspace');
      expect(cell(1, 1).textContent).not.toBe('NULL');
      await press(cell(1, 1), 'Backspace', { metaKey: true });
      expect(bodyRows()[1].classList).not.toContain('deleted');
      expect((element.querySelector('.add-row') as HTMLButtonElement).disabled).toBe(true);
      await mouse('dblclick', cell(1, 1));
      expect(editorField()!.readOnly).toBe(true);
    });

    it('adds an inserted row that shows defaults until edited', async () => {
      (element.querySelector('.add-row') as HTMLButtonElement).click();
      await fixture.whenStable();
      const inserted = bodyRows()[3];
      expect(inserted.classList).toContain('inserted');
      expect(inserted.querySelector('th')!.textContent!.trim()).toBe('+');
      expect(cell(3, 1).textContent).toBe('DEFAULT');
      expect(document.activeElement).toBe(cell(3, 0));
      await mouse('mousedown', cell(3, 1));
      await press(cell(3, 1), 'Enter');
      await commit('Isidora');
      expect(cell(3, 1).textContent).toBe('Isidora');
    });

    it('emits the pending changes on Save and drops them on Discard', async () => {
      await mouse('dblclick', cell(1, 1));
      await commit('Mateo Rojas');
      await mouse('mousedown', cell(0, 0));
      await press(cell(0, 0), 'Backspace', { metaKey: true });
      expect(element.querySelector('app-pending-changes-bar .count')!.textContent).toBe(
        '2 rows changed',
      );
      const bar = element.querySelector('app-pending-changes-bar')!;
      const barButton = (label: string) =>
        [...bar.querySelectorAll<HTMLButtonElement>('button')].find(
          (b) => b.textContent!.trim() === label,
        )!;
      expect(barButton('Preview SQL')).toBeDefined();
      barButton('Save').click();
      expect(saved).toEqual([
        [
          { kind: 'delete', key: [['id', int(1)]] },
          {
            kind: 'update',
            key: [['id', int('9007199254740993')]],
            set: [['name', text('Mateo Rojas')]],
            defaults: [],
          },
        ],
      ]);
      barButton('Discard').click();
      await fixture.whenStable();
      expect(element.querySelector('app-pending-changes-bar')).toBeNull();
      expect(cell(1, 1).textContent).toBe('Mateo');
    });

    it('starts clean when the rows change, as after a save and reload', async () => {
      await mouse('dblclick', cell(1, 1));
      await commit('changed');
      fixture.componentRef.setInput(
        'rows',
        ROWS.map((row) => [...row]),
      );
      await fixture.whenStable();
      expect(element.querySelector('app-pending-changes-bar')).toBeNull();
      expect(fixture.componentInstance.buffer.hasChanges()).toBe(false);
    });

    it('is read-only when a key column is missing from the result', async () => {
      fixture.componentRef.setInput('keyColumns', ['missing']);
      await fixture.whenStable();
      await press(cell(0, 1), 'Enter');
      expect(editorField()!.readOnly).toBe(true);
    });
  });
});
