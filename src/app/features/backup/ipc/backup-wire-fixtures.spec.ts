import { BackupError } from '@core/ipc/errors/backup-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import backupErrorFixture from '@core/ipc/testing/fixtures/backup-error.json';
import backupProgressFixture from '@core/ipc/testing/fixtures/backup-progress.json';
import backupRecordFixture from '@core/ipc/testing/fixtures/backup-record.json';
import backupSummaryFixture from '@core/ipc/testing/fixtures/backup-summary.json';
import restoreProgressFixture from '@core/ipc/testing/fixtures/restore-progress.json';
import restoreSummaryFixture from '@core/ipc/testing/fixtures/restore-summary.json';
import { BackupProgress } from './backup-progress';
import { BackupRecord } from './backup-record';
import { BackupSummary } from './backup-summary';
import { RestoreProgress, RestoreSummary } from './restore-result';

/** The backup types against what Rust writes (`backup/fixtures.rs`). */
describe('backup wire fixtures', () => {
  const path = '/Users/me/Documents/Oxbow Backups/Shop/2026-11-10 14.32.05.sql.gz';

  it('BackupProgress', () => {
    const expected: BackupProgress[] = [
      { table: 'public.orders', tablesDone: 2, tableCount: 9, rows: 120000 },
    ];

    expect(backupProgressFixture).toEqual(expected);
  });

  it('BackupSummary', () => {
    const expected: BackupSummary[] = [
      {
        path,
        sizeBytes: 1048576,
        database: 'shop',
        tables: 9,
        rows: 250000,
        notExported: [
          {
            kind: 'policy',
            name: 'public.orders.own_orders',
            reason: 'row-level security is not exported',
          },
        ],
      },
    ];

    expect(backupSummaryFixture).toEqual(expected);
  });

  it('BackupRecord', () => {
    const record = (schema: string | null): BackupRecord => ({
      connectionId: 'c1',
      path,
      database: 'shop',
      schema,
      createdAtMs: 1794321125000,
      sizeBytes: 1048576,
    });

    expect(backupRecordFixture).toEqual([record(null), record('public')]);
  });

  it('RestoreProgress and RestoreSummary', () => {
    const progress: RestoreProgress[] = [
      { bytesRead: 524288, bytesTotal: 1048576, statements: 340 },
    ];
    const summary: RestoreSummary[] = [{ database: 'shop_copy', statements: 680 }];

    expect(restoreProgressFixture).toEqual(progress);
    expect(restoreSummaryFixture).toEqual(summary);
  });

  it('BackupError', () => {
    const expected: BackupError[] = [
      { kind: 'backupWriteFailed', message: 'No space left on device' },
      { kind: 'backupStopped' },
      { kind: 'backupUnreadableRows', table: 'public.orders' },
      { kind: 'backupListFailed', message: 'Permission denied' },
      { kind: 'restoreFileUnreadable', message: 'No such file or directory' },
      { kind: 'restoreFileNotText' },
      { kind: 'restoreIntoReadOnly' },
      { kind: 'restoreIntoNotEmpty', database: 'shop', relations: 12 },
      { kind: 'restoreNotConfirmed', database: 'shop' },
      {
        kind: 'restoreFailed',
        statement: 41,
        excerpt: 'CREATE TABLE `orders`',
        error: { kind: 'query', message: "Table 'orders' already exists", code: '1050' },
        rolledBack: false,
        applied: ['CREATE TABLE `customers`', 'INSERT INTO `customers` (3 statements)'],
      },
      { kind: 'restoreStopped', rolledBack: true, applied: [] },
    ];

    expect(backupErrorFixture).toEqual(expected);
    expect(backupErrorFixture.map((error) => toIpcError(error).kind)).not.toContain('transport');
  });
});
