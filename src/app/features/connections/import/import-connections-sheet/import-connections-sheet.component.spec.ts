import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ImportConnectionsSheetComponent } from '@connections/import/import-connections-sheet/import-connections-sheet.component';
import { FoundConnection, ScanReport } from '@connections/import/ipc/scan-report';
import { ImportOutcome } from '@connections/import/ipc/import-outcome';

const found = (key: string, extra: Partial<FoundConnection> = {}): FoundConnection => ({
  key,
  source: 'dbeaver',
  config: {
    id: '',
    name: key,
    engine: 'postgres',
    host: 'db.example.com',
    port: 5432,
    user: 'app',
    database: null,
    tls: 'prefer',
    caFile: null,
    clientCertificate: null,
    secretRef: null,
    ssh: null,
    queryTimeoutSeconds: null,
    readOnly: false,
  },
  password: 'included',
  duplicateOf: null,
  ...extra,
});

describe('ImportConnectionsSheetComponent', () => {
  let fixture: ComponentFixture<ImportConnectionsSheetComponent>;
  let host: HTMLElement;
  let imports: InvokeArgs[];
  let report: ScanReport;
  let outcome: ImportOutcome;

  const settle = async () => {
    for (let tick = 0; tick < 5; tick++) {
      await fixture.whenStable();
      fixture.detectChanges();
    }
  };
  const button = (label: string) =>
    [...host.querySelectorAll('button')].find((candidate) =>
      candidate.textContent?.includes(label),
    )!;
  const boxes = () => [...host.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];

  beforeEach(async () => {
    imports = [];
    report = {
      sources: [
        { source: 'tablePlus', present: false, notes: [] },
        { source: 'dbeaver', present: true, notes: [{ kind: 'passwordsUnreadable' }] },
        { source: 'dataGrip', present: false, notes: [] },
        { source: 'pgpass', present: false, notes: [] },
        { source: 'myCnf', present: false, notes: [] },
      ],
      connections: [
        found('Production', { password: 'unreadable' }),
        found('Staging', { duplicateOf: 'Staging DB' }),
      ],
    };
    outcome = { imported: 1, withoutPassword: 1 };
    mockIPC((cmd, args) => {
      if (cmd === 'scan_connection_imports') {
        return report;
      }
      if (cmd === 'import_connections') {
        imports.push(args!);
        return outcome;
      }
      return null;
    });
    fixture = TestBed.createComponent(ImportConnectionsSheetComponent);
    host = fixture.nativeElement;
    fixture.detectChanges();
    await settle();
  });

  afterEach(() => clearMocks());

  it('lists what it found by source, checking all but the connections Oxbow has', () => {
    expect(host.textContent).toContain('DBeaver');
    expect(host.textContent).toContain('so they aren’t imported');
    expect(host.textContent).toContain('Saved as “Staging DB”');
    expect(host.textContent).toContain('Without Password');
    expect(host.textContent).toContain(
      'Not found on this computer: TablePlus, DataGrip, ~/.pgpass, ~/.my.cnf.',
    );
    expect(boxes().map((box) => box.checked)).toEqual([true, false]);
    expect(button('Import 1 Connection')).toBeTruthy();
  });

  it('imports the checked connections and says which came without a password', async () => {
    const imported: ImportOutcome[] = [];
    fixture.componentInstance.imported.subscribe((value) => imported.push(value));
    boxes()[1].click();
    await settle();

    button('Import 2 Connections').click();
    await settle();

    expect(imports).toEqual([{ keys: ['Production', 'Staging'] }]);
    expect(imported).toEqual([outcome]);
    expect(host.textContent).toContain('1 came without its password');
    expect(button('Done')).toBeTruthy();
  });
});
