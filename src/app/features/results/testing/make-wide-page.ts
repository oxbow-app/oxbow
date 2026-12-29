import { Cell } from '@core/ipc/common/cell';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';
import { makeColumn } from '@core/ipc/testing/make-column';

const KINDS: readonly ((row: number) => Cell)[] = [
  (row) => ({ type: 'int', value: row }),
  (row) => ({ type: 'text', value: `Customer ${row}` }),
  (row) => ({ type: 'decimal', value: `${row}.50` }),
  (row) => ({ type: 'bool', value: row % 2 === 0 }),
  (row) => ({
    type: 'timestampTz',
    value: `2026-10-${String((row % 28) + 1).padStart(2, '0')} 09:14:07+00`,
  }),
  (row) =>
    row % 7 === 0 ? { type: 'null' } : { type: 'json', value: `{"n": ${row}, "tags": ["a", "b"]}` },
];

/** A page of mixed-type rows for the benchmark: `rows` × `cols`, the first column an `int` primary key. */
export function makeWidePage(rows: number, cols: number): { columns: ColumnMeta[]; rows: Row[] } {
  const columns = Array.from({ length: cols }, (_, col) =>
    makeColumn(col === 0 ? 'id' : `column_${col}`, col === 0 ? 'int4' : 'text', {
      isPrimaryKey: col === 0,
    }),
  );
  const data = Array.from({ length: rows }, (_, row) =>
    Array.from({ length: cols }, (_, col) => KINDS[col % KINDS.length](row)),
  );
  return { columns, rows: data };
}
