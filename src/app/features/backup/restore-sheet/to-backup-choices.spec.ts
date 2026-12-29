import { BackupRecord } from '@backup/ipc/backup-record';
import { toBackupChoices } from './to-backup-choices';

const record = (path: string, schema: string | null): BackupRecord => ({
  connectionId: 'c1',
  path,
  database: 'shop',
  schema,
  createdAtMs: new Date(2026, 10, 10, 14, 32).getTime(),
  sizeBytes: 1_048_576,
});

describe('toBackupChoices', () => {
  it('shows a remembered backup by date, with what it holds and its size', () => {
    const [choice] = toBackupChoices([record('/b/a.sql.gz', 'public')], []);

    expect(choice).toEqual({
      path: '/b/a.sql.gz',
      title: 'Nov 10, 2026, 2:32 PM',
      details: 'shop · public · 1.0 MB',
    });
  });

  it('leaves out the schema of a whole-database backup', () => {
    expect(toBackupChoices([record('/b/a.sql.gz', null)], [])[0].details).toBe('shop · 1.0 MB');
  });

  it('puts chosen files first, by name, and shows a remembered one once', () => {
    const choices = toBackupChoices([record('/b/a.sql.gz', null)], ['/x/dump.sql', '/b/a.sql.gz']);

    expect(choices.map((choice) => choice.title)).toEqual(['dump.sql', 'Nov 10, 2026, 2:32 PM']);
    expect(choices[0].details).toBe('Chosen file');
  });
});
