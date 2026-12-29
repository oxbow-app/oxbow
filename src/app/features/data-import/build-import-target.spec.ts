import { buildImportTarget } from './build-import-target';
import { ImportTargetDraft } from './models/import-target-draft';

const draft: ImportTargetDraft = {
  destination: 'existing',
  schema: 'public',
  table: 'people',
  mapping: new Map([
    ['ID', 'id'],
    ['Notes', null],
  ]),
  newTableName: 'people_2026',
  newColumns: [
    { source: 'ID', name: 'id', dataType: 'integer', included: true },
    { source: 'Notes', name: 'notes', dataType: 'text', included: false },
  ],
  primaryKey: 'ID',
};

describe('buildImportTarget', () => {
  it('sends only the mapped columns into an existing table', () => {
    expect(buildImportTarget(draft)).toEqual({
      kind: 'existingTable',
      schema: 'public',
      table: 'people',
      columns: [{ source: 'ID', target: 'id' }],
    });
  });

  it('needs a table and at least one mapped column', () => {
    expect(buildImportTarget({ ...draft, table: null })).toBeNull();
    expect(buildImportTarget({ ...draft, mapping: new Map([['ID', null]]) })).toBeNull();
  });

  it('builds a new table from the included columns, keyed by its new name', () => {
    expect(buildImportTarget({ ...draft, destination: 'new' })).toEqual({
      kind: 'newTable',
      schema: 'public',
      table: 'people_2026',
      columns: [{ source: 'ID', name: 'id', dataType: 'integer' }],
      primaryKey: ['id'],
    });
  });

  it('leaves out a primary key on a column that is not imported', () => {
    const target = buildImportTarget({ ...draft, destination: 'new', primaryKey: 'Notes' });

    expect(target).toMatchObject({ primaryKey: [] });
  });

  it('needs a table name and a name and type for every included column', () => {
    const blankType = [{ source: 'ID', name: 'id', dataType: ' ', included: true }];

    expect(buildImportTarget({ ...draft, destination: 'new', newTableName: ' ' })).toBeNull();
    expect(buildImportTarget({ ...draft, destination: 'new', newColumns: blankType })).toBeNull();
  });
});
