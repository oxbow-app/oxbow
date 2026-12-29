import { signal } from '@angular/core';
import { ComponentFixture, DeferBlockState, TestBed } from '@angular/core/testing';
import { Cell } from '@core/ipc/common/cell';
import { NO_COLUMN_LAYOUT } from '@results/grid/columns/models/column-layout';
import { Row } from '@core/ipc/common/row';
import { SortKey } from '@core/ipc/common/sort-key';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { StatementResult } from '@query-tabs/models/statement-result';
import { QuerySession } from '@query-tabs/query-session';
import { StatementResultViewComponent } from '@query-tabs/statement-result/statement-result.component';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { makeColumn } from '@core/ipc/testing/make-column';
import { SessionStateService } from '@session/session-state.service';

const COLUMNS = [makeColumn('id', 'int8'), makeColumn('name', 'text')];
const ROWS: Row[] = [
  [
    { type: 'int', value: 2 },
    { type: 'text', value: 'b' },
  ],
  [
    { type: 'int', value: 1 },
    { type: 'text', value: 'a' },
  ],
  [
    { type: 'int', value: 3 },
    { type: 'text', value: 'c' },
  ],
];

/** The id of each row, as the cells show it. */
const ids = (rows: readonly Row[]) => rows.map((row) => (row[0] as Cell & { value: number }).value);

describe('StatementResultViewComponent', () => {
  let fixture: ComponentFixture<StatementResultViewComponent>;
  let element: HTMLElement;
  let sorted: SortKey[][];
  /** The rows the fake backend serves, in the order of the last sort. */
  let served: Row[];
  const popup = vi.fn<
    (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
  >(async () => undefined);

  /** An editor result over `ROWS` whose sort and pages come from a fake backend. */
  async function editorRun(): Promise<QueryRun> {
    const run = new QueryRun(
      async (onEvent) => {
        onEvent({ kind: 'columns', columns: COLUMNS });
        onEvent({ kind: 'rows', rows: ROWS });
        return {
          summary: {
            rowsReturned: ROWS.length,
            rowsAffected: null,
            elapsedMs: 1,
            timeZone: null,
            stoppedEarly: false,
            messages: [],
          },
          pageSize: 100,
          offset: 0,
          rowsBuffered: ROWS.length,
          truncated: false,
          atMemoryLimit: false,
          fetchMore: null,
          hasMore: false,
          stableOrder: null,
          keyColumns: [],
          editable: false,
          editTarget: null,
          columnSources: [],
          resultId: 'result-1',
          changesSchema: false,
          sorter: async (sort) => {
            sorted.push(sort);
            const [key] = sort;
            served =
              key === undefined
                ? ROWS
                : [...ROWS].sort((a, b) => {
                    const delta = ids([a])[0] - ids([b])[0];
                    return key.direction === 'asc' ? delta : -delta;
                  });
            return sort;
          },
          loader: {
            buffered: true,
            load: (offset: number) => Promise.resolve({ rows: served, hasMore: false, offset }),
            release: () => Promise.resolve(),
          },
        };
      },
      () => Promise.resolve(),
    );
    await run.finished;
    return run;
  }

  async function render(run: QueryRun) {
    sorted = [];
    served = ROWS;
    popup.mockClear();
    TestBed.configureTestingModule({
      providers: [
        { provide: NativeMenuIpcService, useValue: { popup } },
        { provide: CLIPBOARD, useValue: () => Promise.resolve() },
        { provide: SessionStateService, useValue: { connection: signal(null) } },
      ],
    });
    const result: StatementResult = {
      id: 'result:1',
      index: 0,
      label: '1. SELECT',
      request: { sql: 'select * from items', span: { start: 0, end: 19 } },
      parameters: null,
      run,
      transposed: signal(false),
      columnLayout: signal(NO_COLUMN_LAYOUT),
      unsavedEdits: signal(signal(false)),
      saving: signal(false),
      saveError: signal(null),
    };
    fixture = TestBed.createComponent(StatementResultViewComponent);
    fixture.componentRef.setInput('result', result);
    fixture.componentRef.setInput('session', {} as QuerySession);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
    const [grid] = await fixture.getDeferBlocks();
    await grid.render(DeferBlockState.Complete);
    // The loading block stays at least its `minimum` (150ms) before the grid replaces it.
    await new Promise((resolve) => setTimeout(resolve, 200));
    await settle();
  }

  async function settle() {
    await fixture.whenStable();
    await new Promise((resolve) => setTimeout(resolve));
    await fixture.whenStable();
  }

  const headers = () => [...element.querySelectorAll<HTMLElement>('thead th.column')];
  const sortButton = (col: number) =>
    headers()[col].querySelector<HTMLButtonElement>('button.sort')!;
  const shownIds = () =>
    [...element.querySelectorAll('tbody tr[data-row]')].map((row) =>
      Number(row.querySelector('td[data-col="0"]')!.textContent),
    );

  it('sorts the loaded rows from a header click, like a table tab', async () => {
    await render(await editorRun());
    expect(headers()[0].getAttribute('aria-sort')).toBe('none');

    sortButton(0).click();
    await settle();

    expect(sorted).toEqual([[{ column: 'id', direction: 'asc' }]]);
    expect(headers()[0].getAttribute('aria-sort')).toBe('ascending');
    expect(shownIds()).toEqual([1, 2, 3]);

    sortButton(0).click();
    await settle();

    expect(headers()[0].getAttribute('aria-sort')).toBe('descending');
    expect(shownIds()).toEqual([3, 2, 1]);
  });

  it('offers the header menu sort items and clears the sort back to the database order', async () => {
    await render(await editorRun());
    sortButton(0).click();
    await settle();

    headers()[0].dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }),
    );
    await settle();
    const items = popup.mock.calls[0][0];
    expect(items.map((item) => (item.kind === 'item' ? item.text : '-'))).toEqual([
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
    const clear = items.find((item) => item.kind === 'item' && item.text === 'Clear Sort');
    if (clear?.kind === 'item') {
      clear.choose();
    }
    await settle();

    expect(sorted.at(-1)).toEqual([]);
    expect(headers()[0].getAttribute('aria-sort')).toBe('none');
    expect(shownIds()).toEqual([2, 1, 3]);
  });

  it('waits for the rows to load before it sorts', async () => {
    let finish: () => void = () => undefined;
    const running = new QueryRun(
      (onEvent) =>
        new Promise((_, reject) => {
          onEvent({ kind: 'columns', columns: COLUMNS });
          onEvent({ kind: 'rows', rows: ROWS });
          finish = () => reject({ kind: 'cancelled' });
        }),
      () => Promise.resolve(),
    );
    await render(running);

    expect(sortButton(0).disabled).toBe(true);
    expect(sortButton(0).title).toBe('Sorting is available once the rows have loaded');
    finish();
  });
});
