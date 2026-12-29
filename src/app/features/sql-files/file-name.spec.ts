import { fileName } from '@sql-files/file-name';

describe('fileName', () => {
  it('is the last part of a path, with either separator', () => {
    expect(fileName('/home/me/reports/monthly.sql')).toBe('monthly.sql');
    expect(fileName('C:\\reports\\monthly.sql')).toBe('monthly.sql');
  });

  it('keeps a bare name', () => {
    expect(fileName('monthly.sql')).toBe('monthly.sql');
  });
});
