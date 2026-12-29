import { insertChanges } from '@results/grid/editing/insert-changes';

describe('insertChanges', () => {
  it('makes one insert per row with the selected columns, leaving defaults out', () => {
    const name = { type: 'text', value: 'Ada' } as const;
    const id = { type: 'int', value: 1 } as const;
    const empty = { type: 'null' } as const;

    expect(
      insertChanges(
        [
          [id, name],
          [empty, undefined],
        ],
        ['id', 'name'],
      ),
    ).toEqual([
      {
        kind: 'insert',
        values: [
          ['id', id],
          ['name', name],
        ],
      },
      { kind: 'insert', values: [['id', empty]] },
    ]);
  });
});
