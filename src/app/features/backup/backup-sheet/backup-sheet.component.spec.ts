import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { BackupProgress } from '@backup/ipc/backup-progress';
import { BackupSummary } from '@backup/ipc/backup-summary';
import { BackupSheetComponent } from './backup-sheet.component';

const summary: BackupSummary = {
  path: '/Users/me/Documents/Oxbow Backups/Shop/2026-11-10 14.32.05.sql.gz',
  sizeBytes: 1_048_576,
  database: 'shop',
  tables: 9,
  rows: 250_000,
  notExported: [{ kind: 'policy', name: 'public.orders.own_orders', reason: 'not exported' }],
};

describe('BackupSheetComponent', () => {
  let fixture: ComponentFixture<BackupSheetComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let backup: (args: InvokeArgs | undefined) => unknown;
  const close = vi.fn();

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const settle = async (): Promise<void> => {
    for (let pass = 0; pass < 4; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
    fixture.detectChanges();
  };
  const backupArgs = (): Record<string, unknown> | undefined =>
    calls.find((call) => call.cmd === 'backup_database')?.args as Record<string, unknown>;

  async function render(engine: 'postgres' | 'mySql' | 'sqlite'): Promise<void> {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'list_databases':
          return [
            { name: 'shop', isSystem: false, isCurrent: true },
            { name: 'crm', isSystem: false, isCurrent: false },
            { name: 'postgres', isSystem: true, isCurrent: false },
          ];
        case 'list_backup_schemas':
          return ['public', 'sales'];
        case 'default_backup_folder':
          return '/Users/me/Documents/Oxbow Backups/Shop';
        case 'plugin:path|resolve_directory':
          return '/Users/me';
        case 'backup_database':
          return backup(args);
        default:
          return undefined;
      }
    });
    fixture = TestBed.createComponent(BackupSheetComponent);
    fixture.componentRef.setInput('sessionId', 's1');
    fixture.componentRef.setInput('engine', engine);
    await settle();
  }

  beforeEach(() => {
    close.mockClear();
    backup = () => summary;
    TestBed.configureTestingModule({
      providers: [{ provide: BackupSheetsService, useValue: { close } }],
    });
  });

  afterEach(() => clearMocks());

  it('backs up the window’s database into the default folder, named by date and time', async () => {
    await render('postgres');

    expect(text()).toContain('~/Documents/Oxbow Backups/Shop');
    expect(text()).not.toContain('postgres');
    button('Back Up').click();
    await settle();

    expect(backupArgs()).toMatchObject({
      sessionId: 's1',
      database: null,
      schema: null,
      folder: '/Users/me/Documents/Oxbow Backups/Shop',
    });
    expect(backupArgs()?.['fileName']).toMatch(/^\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d\.sql\.gz$/);
  });

  it('backs up one schema of another database', async () => {
    await render('postgres');
    const [database, schema] = fixture.nativeElement.querySelectorAll('select');
    database.value = 'crm';
    database.dispatchEvent(new Event('change'));
    await settle();
    schema.value = 'sales';
    schema.dispatchEvent(new Event('change'));
    button('Back Up').click();
    await settle();

    expect(backupArgs()).toMatchObject({ database: 'crm', schema: 'sales' });
    expect(calls).toContainEqual({
      cmd: 'list_backup_schemas',
      args: { sessionId: 's1', database: 'crm' },
    });
  });

  it('offers no schema where a database has none of its own', async () => {
    await render('mySql');

    expect(text()).not.toContain('All Schemas');
    expect(text()).toContain('mysql can restore too');
  });

  it('shows the table being read, and stops the job it started', async () => {
    let send: ((progress: BackupProgress) => void) | undefined;
    backup = (args) => {
      send = (progress) =>
        (args as { onEvent: Channel<BackupProgress> }).onEvent.onmessage(progress);
      return new Promise(() => undefined);
    };
    await render('postgres');
    button('Back Up').click();
    await settle();
    send?.({ table: 'public.orders', tablesDone: 2, tableCount: 9, rows: 120_000 });
    await settle();

    expect(text()).toContain('Table 3 of 9, public.orders · 120,000 rows');
    button('Stop').click();
    await settle();
    expect(calls).toContainEqual({
      cmd: 'stop_backup_job',
      args: { jobId: backupArgs()?.['jobId'] },
    });
    expect(text()).toContain('Stopping…');
  });

  it('says what it wrote and lists what it left out', async () => {
    await render('postgres');
    button('Back Up').click();
    await settle();

    expect(text()).toContain(
      'Backed up 9 tables and 250,000 rows of shop to 2026-11-10 14.32.05.sql.gz (1.0 MB).',
    );
    expect(text()).toContain('public.orders.own_orders');
    button('Done').click();
    expect(close).toHaveBeenCalled();
  });

  it('says why a backup failed', async () => {
    backup = () => {
      throw { kind: 'backupWriteFailed', message: 'No space left on device' };
    };
    await render('sqlite');
    button('Back Up').click();
    await settle();

    expect(text()).toContain('Oxbow couldn’t write the backup.');
  });
});
