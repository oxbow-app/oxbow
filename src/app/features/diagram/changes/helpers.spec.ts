import { StructureColumn } from '@structure/ipc/table-structure';
import { columnDefOf } from '@diagram/changes/column-def-of';
import { unusedName } from '@diagram/changes/unused-name';

describe('columnDefOf', () => {
  it('keeps what the inspector does not edit, so MySQL does not lose it', () => {
    const column: StructureColumn = {
      name: 'id',
      dataType: 'int',
      nullable: false,
      default: null,
      comment: 'the key',
      identity: 'autoIncrement',
      generated: null,
      onUpdate: null,
      collation: null,
      isPrimaryKey: true,
    };

    expect(columnDefOf(column)).toEqual({
      name: 'id',
      dataType: 'int',
      nullable: false,
      default: null,
      autoIncrement: true,
      onUpdate: null,
      collation: null,
      comment: 'the key',
    });
  });

  it('keeps a PostgreSQL identity, so an alter does not drop it', () => {
    const column: StructureColumn = {
      name: 'id',
      dataType: 'bigint',
      nullable: false,
      default: null,
      comment: null,
      identity: 'byDefault',
      generated: null,
      onUpdate: null,
      collation: null,
      isPrimaryKey: true,
    };

    expect(columnDefOf(column).autoIncrement).toBe(true);
  });
});

describe('unusedName', () => {
  it('numbers a name that is taken', () => {
    expect(unusedName('column', [])).toBe('column');
    expect(unusedName('column', ['column', 'column_2'])).toBe('column_3');
  });
});
