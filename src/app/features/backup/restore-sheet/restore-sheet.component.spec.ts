import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { BackupRecord } from '@backup/ipc/backup-record';
import { McpAccessService } from '@mcp/mcp-access.service';
import { RestoreSheetComponent } from './restore-sheet.component';

const connection = (engine: ConnectionConfig['engine'], readOnly = false): ConnectionConfig => ({
  id: 'c1',
  name: 'Shop',
  engine,
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: engine === 'sqlite' ? '/data/shop.sqlite' : 'shop',
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly,
});

const remembered: BackupRecord = {
  connectionId: 'c1',
  path: '/b/2026-11-10 14.32.05.sql.gz',
  database: 'shop',
  schema: null,
  createdAtMs: new Date(2026, 10, 10, 14, 32).getTime(),
  sizeBytes: 2048,
};

describe('RestoreSheetComponent', () => {
  let fixture: ComponentFixture<RestoreSheetComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let restore: (args: InvokeArgs | undefined) => unknown;
  let sheets: {
    chooseFile: ReturnType<typeof vi.fn>;
    restoredHere: ReturnType<typeof vi.fn>;
    openDatabase: ReturnType<typeof vi.fn>;
    close: ReturnType<typeof vi.fn>;
  };
  const isProtected = signal(false);

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const input = (id: string): HTMLInputElement => fixture.nativeElement.querySelector(`#${id}`);
  const type = (id: string, value: string): void => {
    input(id).value = value;
    input(id).dispatchEvent(new Event('input'));
  };
  const settle = async (): Promise<void> => {
    for (let pass = 0; pass < 4; pass++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
    fixture.detectChanges();
  };
  const restoreArgs = (): Record<string, unknown> | undefined =>
    calls.find((call) => call.cmd === 'restore_backup')?.args as Record<string, unknown>;

  async function render(config: ConnectionConfig): Promise<void> {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'list_backups':
          return [remembered];
        case 'list_databases':
          return [
            { name: 'shop', isSystem: false, isCurrent: true },
            { name: 'taken', isSystem: false, isCurrent: false },
          ];
        case 'restore_backup':
          return restore(args);
        default:
          return undefined;
      }
    });
    fixture = TestBed.createComponent(RestoreSheetComponent);
    fixture.componentRef.setInput('sessionId', 's1');
    fixture.componentRef.setInput('connection', config);
    await settle();
  }

  beforeEach(() => {
    isProtected.set(false);
    restore = () => ({ database: 'shop_restored', statements: 680 });
    sheets = {
      chooseFile: vi.fn(async () => '/x/dump.sql'),
      restoredHere: vi.fn(),
      openDatabase: vi.fn(async () => undefined),
      close: vi.fn(),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: BackupSheetsService, useValue: sheets },
        {
          provide: McpAccessService,
          useValue: { rowOf: () => ({ protected: isProtected() }) },
        },
      ],
    });
  });

  afterEach(() => clearMocks());

  it('restores the newest remembered backup into a new database named after it', async () => {
    await render(connection('postgres'));

    expect(text()).toContain('Nov 10, 2026, 2:32 PM');
    expect(input('restore-new-database').value).toBe('shop_restored');
    button('Restore').click();
    await settle();

    expect(restoreArgs()).toMatchObject({
      sessionId: 's1',
      path: '/b/2026-11-10 14.32.05.sql.gz',
      database: 'shop_restored',
      createDatabase: true,
      confirmation: null,
    });
    expect(text()).toContain('Restored shop_restored: 680 statements ran.');
    button('Open shop_restored').click();
    expect(sheets.openDatabase).toHaveBeenCalledWith('shop_restored');
  });

  it('refuses a name another database has, and says so', async () => {
    await render(connection('postgres'));
    type('restore-new-database', 'taken');
    button('Restore').click();
    await settle();

    expect(restoreArgs()).toBeUndefined();
    expect(text()).toContain('A database has this name.');
  });

  it('restores a chosen file into the window’s own database, then reloads its structure', async () => {
    await render(connection('postgres'));
    button('Choose File…').click();
    await settle();
    const thisDatabase = [...fixture.nativeElement.querySelectorAll('ox-segmented-control label')]
      .find((label: HTMLElement) => label.textContent?.trim() === 'This Database')
      .querySelector('input');
    thisDatabase.click();
    await settle();
    button('Restore').click();
    await settle();

    expect(restoreArgs()).toMatchObject({
      path: '/x/dump.sql',
      database: null,
      createDatabase: false,
    });
    expect(sheets.restoredHere).toHaveBeenCalled();
  });

  it('on SQLite restores only into the connection’s own file', async () => {
    await render(connection('sqlite'));

    expect(text()).not.toContain('New Database');
    expect(text()).toContain('shop.sqlite');
    button('Restore').click();
    await settle();
    expect(restoreArgs()).toMatchObject({ database: null, createDatabase: false });
  });

  it('asks for the database’s name on a protected connection', async () => {
    isProtected.set(true);
    await render(connection('postgres'));
    button('Restore').click();
    await settle();

    expect(restoreArgs()).toBeUndefined();
    expect(text()).toContain('Type shop_restored to confirm.');
    type('restore-confirmation', 'shop_restored');
    button('Restore').click();
    await settle();
    expect(restoreArgs()).toMatchObject({ confirmation: 'shop_restored' });
  });

  it('warns that MySQL keeps a half restore, and lists what it kept', async () => {
    restore = () => {
      throw {
        kind: 'restoreFailed',
        statement: 41,
        excerpt: 'CREATE TABLE `orders`',
        error: { kind: 'query', message: 'exists', code: '1050' },
        rolledBack: false,
        applied: ['CREATE TABLE `customers`'],
      };
    };
    await render(connection('mySql'));

    expect(text()).toContain('MySQL can’t undo schema changes');
    button('Restore').click();
    await settle();
    expect(text()).toContain('The server rejected statement 41');
    expect(text()).toContain('CREATE TABLE `customers`');
  });

  it('restores nothing into a read-only connection and says why', async () => {
    await render(connection('postgres', true));

    expect(text()).toContain('This connection is Read Only');
    expect(text()).not.toContain('Choose File…');
  });
});
