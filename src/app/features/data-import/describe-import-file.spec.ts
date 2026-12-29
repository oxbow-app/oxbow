import { ImportPreview } from '@data-import/ipc/import-preview';
import { describeImportFile, describeRowCount } from './describe-import-file';

const csv: ImportPreview = {
  format: 'csv',
  separator: 'comma',
  encoding: 'utf8',
  sheets: [],
  sheet: null,
  columns: [
    { name: 'title', kind: 'text', suggestedType: 'text' },
    { name: 'author', kind: 'text', suggestedType: 'text' },
    { name: 'price', kind: 'decimal', suggestedType: 'numeric' },
    { name: 'stock', kind: 'integer', suggestedType: 'integer' },
  ],
  typeChoices: [],
  rows: [],
  sampledRows: 3,
  moreRows: false,
};

describe('describeImportFile', () => {
  it('says the counts and how a CSV file was read', () => {
    expect(describeImportFile(csv)).toBe('3 rows, 4 columns, read as CSV with commas in UTF-8');
  });

  it('counts one row and one column in the singular', () => {
    const one = { ...csv, sampledRows: 1, columns: csv.columns.slice(0, 1) };
    expect(describeImportFile(one)).toBe('1 row, 1 column, read as CSV with commas in UTF-8');
  });

  it('says only that there are more rows when the preview stopped early', () => {
    expect(describeRowCount({ ...csv, sampledRows: 1000, moreRows: true })).toBe(
      'More than 1,000 rows',
    );
  });

  it('names the encoding of a TSV file, the sheet of a workbook, and nothing else for JSON', () => {
    expect(describeImportFile({ ...csv, format: 'tsv', separator: 'tab', encoding: 'utf16' })).toBe(
      '3 rows, 4 columns, read as TSV in UTF-16',
    );
    expect(
      describeImportFile({
        ...csv,
        format: 'excel',
        separator: null,
        encoding: null,
        sheet: 'People',
      }),
    ).toBe('3 rows, 4 columns, read from the Excel sheet People');
    expect(describeImportFile({ ...csv, format: 'json', separator: null, encoding: null })).toBe(
      '3 rows, 4 columns, read as JSON',
    );
  });
});
