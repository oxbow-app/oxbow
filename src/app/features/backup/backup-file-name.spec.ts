import { backupCreatedText, backupFileName } from './backup-file-name';

describe('backupFileName', () => {
  const date = new Date(2026, 10, 9, 4, 5, 6);

  it('names the file by local date and time, without colons', () => {
    expect(backupFileName(date)).toBe('2026-11-09 04.05.06.sql.gz');
  });

  it('writes the same moment with colons for the header', () => {
    expect(backupCreatedText(date)).toBe('2026-11-09 04:05:06');
  });
});
