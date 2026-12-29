import { Row } from '@core/ipc/common/row';
import { clampedSelection } from './clamped-selection';
import { defaultFileName } from './default-file-name';
import { exportHint } from './export-hint';
import { exportSourceFor } from './export-source-for';
import { isReadOnlyStatement } from './is-read-only-statement';
import { ExportTarget } from '@export/models/export-target';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { FORMAT_SPECS } from './format-specs';
import { scopeOptions } from './scope-options';
import { finishedRun } from '@results/testing/finished-run';
import { makeColumn } from '@core/ipc/testing/make-column';

const rows: Row[] = [
  [
    { type: 'int', value: 1 },
    { type: 'text', value: 'a' },
  ],
  [
    { type: 'int', value: 2 },
    { type: 'text', value: 'b' },
  ],
  [{ type: 'int', value: 3 }, { type: 'null' }],
];
const columns = [makeColumn('id', 'int8'), makeColumn('name', 'text')];

let editorResult: ExportTarget;
let table: ExportTarget;
const query = (): ExportTarget => editorResult;

beforeEach(async () => {
  editorResult = {
    run: await finishedRun({
      columns,
      rows,
      resultId: 'result-1',
      offset: 200,
      rowsBuffered: 1234,
    }),
    sessionId: 's1',
    origin: { kind: 'query', sql: 'select * from items' },
  };
  table = {
    run: await finishedRun({ columns, rows, resultId: null }),
    sessionId: 's1',
    origin: {
      kind: 'table',
      table: { schema: 'public', table: 'items' },
      view: { sort: [{ column: 'name', direction: 'desc' }], filter: 'id > 1' },
    },
  };
});

describe('exportSourceFor', () => {
  it('reads the current page of an editor result from the buffer', () => {
    expect(exportSourceFor(query(), 'page', null)).toEqual({
      kind: 'result',
      resultId: 'result-1',
      scope: { kind: 'page', offset: 200, size: 3 },
      columns: null,
    });
  });

  it('sends the rows of a table page, which nothing buffers', () => {
    expect(exportSourceFor(table, 'page', null)).toEqual({
      kind: 'rows',
      sessionId: 's1',
      columns: table.run.columns(),
      rows,
    });
  });

  it('turns a selection into buffer indices and column picks', () => {
    const source = exportSourceFor(query(), 'selection', { top: 1, bottom: 2, left: 1, right: 1 });

    expect(source).toEqual({
      kind: 'result',
      resultId: 'result-1',
      scope: { kind: 'rows', indices: [201, 202] },
      columns: [1],
    });
  });

  it('slices a table selection out of the page', () => {
    const source = exportSourceFor(table, 'selection', { top: 0, bottom: 1, left: 1, right: 1 });

    expect(source).toEqual({
      kind: 'rows',
      sessionId: 's1',
      columns: [table.run.columns()[1]],
      rows: [[{ type: 'text', value: 'a' }], [{ type: 'text', value: 'b' }]],
    });
  });

  it('runs the statement or the whole table again', () => {
    expect(exportSourceFor(query(), 'rerun', null)).toEqual({
      kind: 'query',
      sessionId: 's1',
      sql: 'select * from items',
    });
    expect(exportSourceFor(table, 'rerun', null)).toEqual({
      kind: 'table',
      sessionId: 's1',
      schema: 'public',
      table: 'items',
      view: { sort: [{ column: 'name', direction: 'desc' }], filter: 'id > 1' },
    });
  });

  it('has nothing to export without a session or a selection', () => {
    expect(exportSourceFor({ ...query(), sessionId: null }, 'page', null)).toBeNull();
    expect(exportSourceFor(query(), 'selection', null)).toBeNull();
    expect(exportSourceFor(table, 'all', null)).toBeNull();
  });
});

describe('clampedSelection', () => {
  it('leaves out rows inserted in the grid but not saved', () => {
    expect(clampedSelection({ top: 1, bottom: 5, left: 0, right: 0 }, 3)).toEqual({
      top: 1,
      bottom: 2,
      left: 0,
      right: 0,
    });
    expect(clampedSelection({ top: 3, bottom: 4, left: 0, right: 0 }, 3)).toBeNull();
  });
});

describe('scopeOptions', () => {
  it('offers every scope for an editor SELECT, with counts', () => {
    const options = scopeOptions(query(), { top: 0, bottom: 1, left: 0, right: 1 });

    expect(options.map((option) => [option.label, option.available])).toEqual([
      ['Current Page (3 rows)', true],
      ['All Loaded Rows (1,234 rows)', true],
      ['Selection (2 rows × 2 columns)', true],
      ['Run Again to File (All Rows)', true],
    ]);
  });

  it('has no All Loaded Rows for a table and no selection without one', () => {
    const options = scopeOptions(table, null);

    expect(options.map((option) => option.value)).toEqual(['page', 'selection', 'rerun']);
    expect(options[1].available).toBe(false);
  });

  it('never runs a data change again', () => {
    const update: ExportTarget = {
      ...query(),
      origin: { kind: 'query', sql: 'update items set x = 1 returning *' },
    };

    const rerun = scopeOptions(update, null).find((option) => option.value === 'rerun');

    expect(rerun?.available).toBe(false);
  });
});

describe('exportHint for Run Again to File', () => {
  const csv = FORMAT_SPECS[0];
  const hintFor = (view: TableView) =>
    exportHint(
      { ...table, origin: { kind: 'table', table: { schema: 'public', table: 'items' }, view } },
      'rerun',
      csv,
    );

  it('keeps the plain text when the table has neither filter nor sort', () => {
    expect(hintFor({ sort: [], filter: null })).toBe(
      'Reads the whole table again and writes every row to the file. Copy uses loaded rows only.',
    );
  });

  it('says the filter and the sort when both are set', () => {
    expect(hintFor({ sort: [{ column: 'name', direction: 'desc' }], filter: 'id > 1' })).toBe(
      'Reads the table again with this tab’s filter and sort, and writes every matching row to the file. Copy uses loaded rows only.',
    );
  });

  it('says only the filter when just it is set', () => {
    expect(hintFor({ sort: [], filter: 'id > 1' })).toBe(
      'Reads the table again with this tab’s filter, and writes every matching row to the file. Copy uses loaded rows only.',
    );
  });

  it('says only the sort when just it is set, and still writes every row', () => {
    expect(hintFor({ sort: [{ column: 'name', direction: 'asc' }], filter: null })).toBe(
      'Reads the table again with this tab’s sort, and writes every row to the file. Copy uses loaded rows only.',
    );
  });

  it('keeps the query text for an editor result', () => {
    expect(exportHint(query(), 'rerun', csv)).toBe(
      'Runs the query again and writes every row to the file. Copy uses loaded rows only.',
    );
  });
});

describe('isReadOnlyStatement', () => {
  it('accepts reads after comments and rejects changes', () => {
    expect(isReadOnlyStatement('-- latest\n/* all */ SELECT 1')).toBe(true);
    expect(isReadOnlyStatement('with t as (select 1) select * from t')).toBe(true);
    expect(isReadOnlyStatement('show tables')).toBe(true);
    expect(isReadOnlyStatement('insert into t values (1) returning id')).toBe(false);
    expect(isReadOnlyStatement('delete from t')).toBe(false);
  });
});

describe('defaultFileName', () => {
  const day = new Date(2026, 9, 22);

  it('names a table export after the table and the date', () => {
    expect(defaultFileName(table.origin, 'csv', day)).toBe('items-2026-10-22.csv');
  });

  it('names an editor export "query"', () => {
    expect(defaultFileName(query().origin, 'xlsx', day)).toBe('query-2026-10-22.xlsx');
  });

  it('replaces characters a file name cannot hold', () => {
    const origin = {
      kind: 'table' as const,
      table: { schema: null, table: 'a/b:c' },
      view: { sort: [], filter: null },
    };

    expect(defaultFileName(origin, 'json', day)).toBe('a-b-c-2026-10-22.json');
  });
});
