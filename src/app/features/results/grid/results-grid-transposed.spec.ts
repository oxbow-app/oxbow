import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { Row } from '@core/ipc/common/row';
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

/** The grid with records as columns: a row per column of the result, a column per record. */
describe('ResultsGridComponent transposed', () => {
  let fixture: ComponentFixture<ResultsGridComponent>;
  let element: HTMLElement;
  let copied: string[];
  let saved: PendingChange[][];
  let toggles: boolean[];

  async function render(inputs: Partial<{ editable: boolean; transposed: boolean }> = {}) {
    copied = [];
    saved = [];
    toggles = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: CLIPBOARD,
          useValue: (value: string) => (copied.push(value), Promise.resolve()),
        },
      ],
    });
    fixture = TestBed.createComponent(ResultsGridComponent);
    fixture.componentRef.setInput('columns', COLUMNS);
    fixture.componentRef.setInput('rows', ROWS);
    fixture.componentRef.setInput('keyColumns', ['id']);
    fixture.componentRef.setInput('editable', inputs.editable ?? false);
    fixture.componentRef.setInput('rowOffset', 100);
    fixture.componentRef.setInput('transposed', inputs.transposed ?? true);
    fixture.componentInstance.save.subscribe((changes) => saved.push(changes));
    fixture.componentInstance.transposed.subscribe((value) => toggles.push(value));
    element = fixture.nativeElement as HTMLElement;
    document.body.appendChild(element);
    await fixture.whenStable();
  }

  afterEach(() => element.remove());

  /** A cell by the row and column on screen: the result's column, then the record. */
  const cell = (row: number, col: number) =>
    element.querySelector<HTMLTableCellElement>(
      `tbody tr[data-row="${row}"] td[data-col="${col}"]`,
    )!;
  const bodyRows = () => [...element.querySelectorAll<HTMLTableRowElement>('tbody tr')];
  const recordHeaders = () => [...element.querySelectorAll<HTMLElement>('thead th.record')];
  const selectedCells = () =>
    [...element.querySelectorAll('tbody td[aria-selected="true"]')].map(
      (td) => `${td.closest('tr')!.getAttribute('data-row')}:${td.getAttribute('data-col')}`,
    );
  const activeCell = () => element.querySelector('tbody td.active');
  const toggle = () => element.querySelector<HTMLButtonElement>('thead .corner button')!;
  const editorField = () =>
    element.querySelector<HTMLTextAreaElement>('app-cell-editor-popover .field');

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

  async function commit(value: string) {
    const field = editorField()!;
    field.value = value;
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await press(field, 'Enter', { metaKey: true });
  }

  async function clickToggle() {
    toggle().focus();
    toggle().click();
    await fixture.whenStable();
  }

  describe('rendering', () => {
    beforeEach(() => render());

    it('labels each row with a column of the result: key icon, name and faint type', () => {
      const labels = bodyRows().map((tr) => tr.querySelector('th.field')!);
      expect(labels.map((th) => th.querySelector('.name')!.textContent)).toEqual([
        'id',
        'name',
        'active',
        'note',
      ]);
      expect(labels.map((th) => th.querySelector('.type')!.textContent)).toEqual([
        'int8',
        'text',
        'bool',
        'text',
      ]);
      expect(labels[0].querySelector('svg.key')).not.toBeNull();
      expect(labels[1].querySelector('svg.key')).toBeNull();
    });

    it('heads each record column with its row number from the page offset', () => {
      expect(recordHeaders().map((th) => th.textContent!.trim())).toEqual(['101', '102', '103']);
      expect(element.querySelector('thead th.column')).toBeNull();
    });

    it('renders every value with the same text and tone as the normal grid', () => {
      expect(cell(0, 0).textContent).toBe('1');
      expect(cell(0, 0).dataset['tone']).toBe('number');
      expect(cell(0, 1).textContent).toBe('9007199254740993');
      expect(cell(2, 0).dataset['tone']).toBe('bool');
      expect(cell(3, 0).textContent).toBe('NULL');
      expect(cell(3, 0).dataset['tone']).toBe('null');
      expect(cell(3, 2).textContent).toBe('');
      expect(cell(1, 2).textContent).toBe('Valentina');
    });

    it('swaps the ARIA row and column counts', () => {
      const table = element.querySelector('table')!;
      expect(table.getAttribute('aria-rowcount')).toBe('5');
      expect(table.getAttribute('aria-colcount')).toBe('4');
      expect(element.querySelectorAll('tbody td[tabindex="0"]').length).toBe(1);
    });

    it('resizes the labels column and each record column', async () => {
      const cols = () =>
        [...element.querySelectorAll<HTMLTableColElement>('colgroup col[style]')].map((col) =>
          parseInt(col.style.width, 10),
        );
      const before = cols();
      expect(before.length).toBe(4);
      const drag = (handle: Element, by: number) => {
        handle.dispatchEvent(
          new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 100 }),
        );
        handle.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: 100 + by }));
        handle.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientX: 100 + by }));
      };
      drag(element.querySelector('thead .corner .resize')!, 30);
      drag(recordHeaders()[1].querySelector('.resize')!, -20);
      await fixture.whenStable();
      expect(cols()).toEqual([before[0] + 30, before[1], before[2] - 20, before[3]]);
    });
  });

  describe('toggle', () => {
    it('flips with the corner button, keeping the active record focused and visible', async () => {
      await render({ transposed: false });
      expect(toggle().getAttribute('aria-pressed')).toBe('false');
      expect(toggle().getAttribute('title')).toBe('Transpose (⌃⌘T)');
      const normalCell = element.querySelector<HTMLElement>(
        'tbody tr[data-row="2"] td[data-col="1"]',
      )!;
      await mouse('mousedown', normalCell);

      await clickToggle();

      expect(toggles).toEqual([true]);
      expect(toggle().getAttribute('aria-pressed')).toBe('true');
      expect(activeCell()).toBe(cell(1, 2));
      expect(document.activeElement).toBe(cell(1, 2));

      await clickToggle();
      expect(toggles).toEqual([true, false]);
      expect(activeCell()?.closest('tr')?.getAttribute('data-row')).toBe('2');
      expect(activeCell()?.getAttribute('data-col')).toBe('1');
    });

    it('shows a whole selected record as a selected column', async () => {
      await render({ transposed: false });
      await mouse('mousedown', element.querySelectorAll('tbody tr')[1].querySelector('th')!);
      await clickToggle();
      expect(selectedCells()).toEqual(['0:1', '1:1', '2:1', '3:1']);
      expect(recordHeaders()[1].classList).toContain('selected');
    });
  });

  describe('keyboard and selection', () => {
    beforeEach(() => render());

    it('moves down through the columns of a record and right to the next record', async () => {
      cell(0, 0).focus();
      await press(cell(0, 0), 'ArrowDown');
      expect(activeCell()).toBe(cell(1, 0));
      await press(cell(1, 0), 'ArrowRight');
      expect(activeCell()).toBe(cell(1, 1));
      expect(document.activeElement).toBe(cell(1, 1));
    });

    it('jumps to the screen edges with ⌘ and the arrows, and Home goes to the row start', async () => {
      await press(cell(0, 0), 'ArrowRight', { metaKey: true });
      expect(activeCell()).toBe(cell(0, 2));
      await press(cell(0, 2), 'ArrowDown', { metaKey: true });
      expect(activeCell()).toBe(cell(3, 2));
      await press(cell(3, 2), 'Home');
      expect(activeCell()).toBe(cell(3, 0));
      await press(cell(3, 0), 'End', { metaKey: true });
      expect(activeCell()).toBe(cell(3, 2));
    });

    it('extends a range on screen with shift and arrows', async () => {
      await press(cell(0, 0), 'ArrowDown', { shiftKey: true });
      await press(cell(1, 0), 'ArrowRight', { shiftKey: true });
      expect(selectedCells()).toEqual(['0:0', '0:1', '1:0', '1:1']);
    });

    it('selects the row on screen with ⇧Space and the record column with ⌃Space', async () => {
      await mouse('mousedown', cell(1, 1));
      await press(cell(1, 1), ' ', { shiftKey: true });
      expect(selectedCells()).toEqual(['1:0', '1:1', '1:2']);
      expect(bodyRows()[1].querySelector('th')!.classList).toContain('selected');
      await press(cell(1, 1), ' ', { ctrlKey: true });
      expect(selectedCells()).toEqual(['0:1', '1:1', '2:1', '3:1']);
    });

    it('selects a record from its header and a column of the result from its label', async () => {
      await mouse('mousedown', recordHeaders()[2]);
      expect(selectedCells()).toEqual(['0:2', '1:2', '2:2', '3:2']);
      await mouse('mousedown', bodyRows()[1].querySelector('th')!);
      expect(selectedCells()).toEqual(['1:0', '1:1', '1:2']);
    });

    it('selects by dragging', async () => {
      await mouse('mousedown', cell(1, 0));
      await mouse('mouseover', cell(2, 1));
      expect(selectedCells()).toEqual(['1:0', '1:1', '2:0', '2:1']);
    });

    it('copies the selection as TSV laid out as shown', async () => {
      await mouse('mousedown', cell(1, 0));
      await mouse('mousedown', cell(3, 1), { shiftKey: true });
      await press(cell(3, 1), 'c', { metaKey: true });
      expect(copied).toEqual(['Lucía\tMateo\ntrue\tfalse\nNULL\tvip']);
    });
  });

  describe('editing', () => {
    beforeEach(() => render({ editable: true }));

    it('edits a record cell in the popover anchored to it', async () => {
      await mouse('dblclick', cell(1, 1));
      expect(editorField()!.value).toBe('Mateo');
      expect(cell(1, 1).style.getPropertyValue('anchor-name')).toMatch(/^--ox-cell-editor-/);
      await commit('Mateo Rojas');
      expect(cell(1, 1).textContent).toBe('Mateo Rojas');
      expect(cell(1, 1).classList).toContain('edited');
      expect(activeCell()).toBe(cell(1, 1));
      expect(cell(1, 1).style.getPropertyValue('anchor-name')).toBe('');
      expect(element.querySelector('app-pending-changes-bar .count')!.textContent).toBe(
        '1 row changed',
      );
    });

    it('shares the edit buffer with the normal orientation', async () => {
      await mouse('dblclick', cell(3, 0));
      await commit('first');
      await clickToggle();
      const normal = (row: number, col: number) =>
        element.querySelector(`tbody tr[data-row="${row}"] td[data-col="${col}"]`)!;
      expect(normal(0, 3).textContent).toBe('first');
      expect(normal(0, 3).classList).toContain('edited');

      await mouse('dblclick', normal(2, 1));
      await commit('Valentina R.');
      await clickToggle();
      expect(cell(1, 2).textContent).toBe('Valentina R.');
      expect(cell(1, 2).classList).toContain('edited');
      expect(cell(3, 0).classList).toContain('edited');
      expect(element.querySelector('app-pending-changes-bar .count')!.textContent).toBe(
        '2 rows changed',
      );

      element.querySelectorAll<HTMLButtonElement>('app-pending-changes-bar button')[1].click();
      expect(saved).toEqual([
        [
          { kind: 'update', key: [['id', int(1)]], set: [['note', text('first')]], defaults: [] },
          {
            kind: 'update',
            key: [['id', int(3)]],
            set: [['name', text('Valentina R.')]],
            defaults: [],
          },
        ],
      ]);
    });

    it('marks the record column for delete with ⌘⌫, in both orientations', async () => {
      await mouse('mousedown', cell(1, 2));
      await press(cell(1, 2), 'Backspace', { metaKey: true });
      expect(
        bodyRows().map((tr) => tr.querySelector<HTMLElement>('td[data-col="2"]')!.dataset['state']),
      ).toEqual(['deleted', 'deleted', 'deleted', 'deleted']);
      expect(cell(1, 1).dataset['state']).toBe('clean');
      expect(recordHeaders()[2].classList).toContain('deleted');
      await clickToggle();
      expect(element.querySelectorAll('tbody tr')[2].classList).toContain('deleted');
    });

    it('sets the selected cells to NULL with ⌫', async () => {
      await mouse('mousedown', cell(3, 1));
      await press(cell(3, 1), 'Backspace');
      expect(cell(3, 1).textContent).toBe('NULL');
      expect(cell(3, 1).classList).toContain('edited');
    });

    it('adds a record as a new column that shows defaults until edited', async () => {
      element.querySelector<HTMLButtonElement>('thead .add-record button')!.click();
      await fixture.whenStable();
      expect(recordHeaders().map((th) => th.textContent!.trim())).toEqual([
        '101',
        '102',
        '103',
        '+',
      ]);
      expect(recordHeaders()[3].classList).toContain('inserted');
      expect(cell(1, 3).textContent).toBe('DEFAULT');
      expect(cell(1, 3).dataset['state']).toBe('inserted');
      expect(document.activeElement).toBe(cell(0, 3));
      await mouse('mousedown', cell(1, 3));
      await press(cell(1, 3), 'Enter');
      await commit('Isidora');
      expect(cell(1, 3).textContent).toBe('Isidora');
    });

    it('closes an open editor when the orientation changes', async () => {
      await mouse('dblclick', cell(1, 0));
      expect(editorField()).not.toBeNull();
      fixture.componentRef.setInput('transposed', false);
      await fixture.whenStable();
      expect(editorField()).toBeNull();
    });
  });
});
