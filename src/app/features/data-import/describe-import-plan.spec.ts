import { ImportPreview } from '@data-import/ipc/import-preview';
import { ImportTargetDraft } from '@data-import/models/import-target-draft';
import { describeImportPlan, importButtonLabel } from './describe-import-plan';

const preview: ImportPreview = {
  format: 'csv',
  separator: 'comma',
  encoding: 'utf8',
  sheets: [],
  sheet: null,
  columns: [{ name: 'title', kind: 'text', suggestedType: 'text' }],
  typeChoices: [],
  rows: [],
  sampledRows: 3,
  moreRows: false,
};

const intoNew: ImportTargetDraft = {
  destination: 'new',
  schema: 'public',
  table: null,
  mapping: new Map(),
  newTableName: 'new_books',
  newColumns: [{ source: 'title', name: 'title', dataType: 'text', included: true }],
  primaryKey: null,
};

describe('describeImportPlan', () => {
  it('says how many rows go into the new table', () => {
    expect(describeImportPlan(preview, intoNew)).toBe(
      '3 rows into a new table, new_books. All or nothing.',
    );
  });

  it('says every row when the file goes on past the preview', () => {
    expect(describeImportPlan({ ...preview, moreRows: true }, intoNew)).toBe(
      'Every row into a new table, new_books. All or nothing.',
    );
  });

  it('names the existing table', () => {
    const draft: ImportTargetDraft = {
      ...intoNew,
      destination: 'existing',
      table: 'books',
      mapping: new Map([['title', 'title']]),
    };
    expect(describeImportPlan({ ...preview, sampledRows: 1 }, draft)).toBe(
      '1 row into books. All or nothing.',
    );
  });

  it('says what is missing before the rows can go', () => {
    expect(describeImportPlan(preview, { ...intoNew, newTableName: ' ' })).toBe(
      'Give the new table a name.',
    );
    expect(
      describeImportPlan(preview, {
        ...intoNew,
        newColumns: [{ source: 'title', name: 'title', dataType: 'text', included: false }],
      }),
    ).toBe('Pick at least one column to import.');
    expect(
      describeImportPlan(preview, {
        ...intoNew,
        newColumns: [{ source: 'title', name: '', dataType: 'text', included: true }],
      }),
    ).toBe('Every column needs a name and a type.');
    expect(
      describeImportPlan(preview, {
        ...intoNew,
        destination: 'existing',
        table: 'books',
        mapping: new Map([['title', null]]),
      }),
    ).toBe('Pick a table column for at least one file column.');
  });
});

describe('importButtonLabel', () => {
  it('counts the rows the file holds', () => {
    expect(importButtonLabel(preview)).toBe('Import 3 Rows');
    expect(importButtonLabel({ ...preview, sampledRows: 1 })).toBe('Import 1 Row');
    expect(importButtonLabel({ ...preview, sampledRows: 1000, moreRows: true })).toBe(
      'Import All Rows',
    );
    expect(importButtonLabel(undefined)).toBe('Import');
  });
});
