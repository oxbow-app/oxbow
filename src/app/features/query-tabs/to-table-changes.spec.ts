import { ColumnMeta } from '@core/ipc/common/column-meta';
import { toTableChanges } from './to-table-changes';

const column = (name: string): ColumnMeta => ({
  name,
  typeName: 'text',
  nullable: null,
  isPrimaryKey: name === 'id',
});

describe('toTableChanges', () => {
  const columns = [column('id'), column('label')];
  const target = { schema: 'public', table: 'people', columns: ['id', 'name'], keyColumns: ['id'] };
  const one = { type: 'int', value: 1 } as const;
  const ada = { type: 'text', value: 'Ada' } as const;

  it('names each result column as its table column', () => {
    expect(
      toTableChanges(
        [
          { kind: 'update', key: [['id', one]], set: [['label', ada]], defaults: ['label'] },
          { kind: 'insert', values: [['label', ada]] },
          { kind: 'delete', key: [['id', one]] },
        ],
        columns,
        target,
      ),
    ).toEqual([
      { kind: 'update', key: [['id', one]], set: [['name', ada]], defaults: ['name'] },
      { kind: 'insert', values: [['name', ada]] },
      { kind: 'delete', key: [['id', one]] },
    ]);
  });
});
