import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { DatabaseInfo } from '@core/ipc/sessions/database-info';
import { DatabaseSwitcherComponent } from '@sidebar/database-switcher/database-switcher.component';
import { SessionStateService } from '@session/session-state.service';

const local: ConnectionConfig = {
  id: 'c1',
  name: 'Local',
  engine: 'mySql',
  host: 'localhost',
  port: 33069,
  user: 'oxbow',
  database: 'oxbow',
  tls: 'require',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

const info = (name: string, isSystem = false, isCurrent = false): DatabaseInfo => ({
  name,
  isSystem,
  isCurrent,
});

describe('DatabaseSwitcherComponent', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let current: string;
  let failSwitch: boolean;

  beforeEach(async () => {
    calls = [];
    current = 'oxbow';
    failSwitch = false;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'open_session':
          return 'session-1';
        case 'list_databases':
          return [
            info('mysql', true, current === 'mysql'),
            info('oxbow', false, current === 'oxbow'),
            info('other', false, current === 'other'),
          ];
        case 'switch_database':
          if (failSwitch) {
            throw { kind: 'query', message: 'denied' };
          }
          current = (args as { database: string }).database;
          return 'session-2';
        case 'session_time_zone':
          return null;
        default:
          return null;
      }
    });
    await TestBed.inject(SessionStateService).connect(local);
  });

  afterEach(() => clearMocks());

  async function render(): Promise<{ host: HTMLElement; select: HTMLSelectElement }> {
    const fixture = TestBed.createComponent(DatabaseSwitcherComponent);
    await fixture.whenStable();
    const host: HTMLElement = fixture.nativeElement;
    return { host, select: host.querySelector('select') as HTMLSelectElement };
  }

  const choose = async (select: HTMLSelectElement, value: string): Promise<void> => {
    select.value = value;
    select.dispatchEvent(new Event('change'));
    await TestBed.inject(SessionStateService).sessionId; // no-op: keeps the signal read explicit
    await new Promise((resolve) => setTimeout(resolve));
  };

  it('lists the regular databases first and the system ones in their own group', async () => {
    const { host, select } = await render();

    const names = [...select.querySelectorAll('option:not([data-action])')].map(
      (option) => (option as HTMLOptionElement).value,
    );
    expect(names).toEqual(['oxbow', 'other', 'mysql']);
    expect(host.querySelectorAll('optgroup[label="System"] option')).toHaveLength(1);
    expect(select.value).toBe('oxbow');
  });

  it('opens New Database… and Drop Database… without leaving the current database', async () => {
    const fixture = TestBed.createComponent(DatabaseSwitcherComponent);
    await fixture.whenStable();
    const host: HTMLElement = fixture.nativeElement;
    const select = host.querySelector('select') as HTMLSelectElement;
    const action = (name: string): void => {
      const option = select.querySelector<HTMLOptionElement>(`option[data-action="${name}"]`)!;
      option.selected = true;
      select.dispatchEvent(new Event('change'));
      fixture.detectChanges();
    };

    action('new');
    const opened = host.querySelector('app-new-database-sheet') !== null;
    host.querySelector<HTMLButtonElement>('app-new-database-sheet button[type="button"]')?.click();
    fixture.detectChanges();
    action('drop');

    expect(opened).toBe(true);
    expect(host.querySelector('app-new-database-sheet')).toBeNull();
    expect(host.querySelector('app-drop-database-sheet')).not.toBeNull();
    expect(select.value).toBe('oxbow');
    expect(calls.some((call) => call.cmd === 'switch_database')).toBe(false);
  });

  it('switches the workspace to the chosen database', async () => {
    const { select } = await render();

    await choose(select, 'other');

    const switched = calls.find((call) => call.cmd === 'switch_database');
    expect(switched?.args).toEqual({ sessionId: 'session-1', database: 'other' });
    expect(TestBed.inject(SessionStateService).sessionId()).toBe('session-2');
  });

  it('does nothing when the current database is chosen again', async () => {
    const { select } = await render();

    await choose(select, 'oxbow');

    expect(calls.some((call) => call.cmd === 'switch_database')).toBe(false);
  });

  it('says why a switch failed and stays on the current database', async () => {
    failSwitch = true;
    const { host, select } = await render();

    await choose(select, 'other');
    await TestBed.inject(SessionStateService).sessionId;

    expect(host.querySelector('[role="alert"]')?.textContent).toContain('couldn’t run');
    expect(select.value).toBe('oxbow');
    expect(TestBed.inject(SessionStateService).sessionId()).toBe('session-1');
  });
});
