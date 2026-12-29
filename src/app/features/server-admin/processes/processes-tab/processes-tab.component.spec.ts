import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ProcessList } from '@server-admin/ipc/process-list';
import { adminTestConnection } from '@server-admin/testing/admin-test-connection';
import { SessionStateService } from '@session/session-state.service';
import { TabsService } from '@tabs/tabs.service';
import { ProcessesTabComponent } from './processes-tab.component';

const LIST: ProcessList = {
  processes: [
    {
      id: 4182,
      user: 'app',
      database: 'shop',
      client: '10.0.0.4:51234',
      application: 'psql',
      state: 'active',
      seconds: 75,
      query: 'SELECT pg_sleep(30)',
    },
  ],
  seesAll: false,
};

describe('ProcessesTabComponent', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];

  async function render(readOnly = false) {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'open_session':
          return 'session-1';
        case 'open_admin_session':
          return 'admin-1';
        case 'list_server_processes':
          return LIST;
        default:
          return null;
      }
    });
    await TestBed.inject(SessionStateService).connect(adminTestConnection(readOnly));
    const tab = TestBed.inject(TabsService).openServer('processes');
    const fixture = TestBed.createComponent(ProcessesTabComponent);
    fixture.componentRef.setInput('tabId', tab.id);
    await fixture.whenStable();
    fixture.detectChanges();
    const host: HTMLElement = fixture.nativeElement;
    const button = (label: string) =>
      host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
    return { fixture, host, button };
  }

  afterEach(() => clearMocks());

  it('lists the sessions it reads on a session of its own', async () => {
    const { host } = await render();

    expect(calls).toContainEqual({ cmd: 'open_admin_session', args: { sessionId: 'session-1' } });
    expect(calls).toContainEqual({ cmd: 'list_server_processes', args: { sessionId: 'admin-1' } });
    const cells = [...host.querySelectorAll('tbody td')].map((cell) => cell.textContent?.trim());
    expect(cells.slice(0, 7)).toEqual([
      '4182',
      'app',
      'shop',
      '10.0.0.4:51234',
      'active',
      '1 min 15 s',
      'SELECT pg_sleep(30)',
    ]);
  });

  it('says when the login cannot see every session', async () => {
    const { host } = await render();

    expect(host.textContent).toContain('sees only its own sessions');
  });

  it('kills a session only after the confirmation', async () => {
    const { fixture, host, button } = await render();

    button('Kill Session')?.click();
    fixture.detectChanges();
    const asked = calls.some((call) => call.cmd === 'kill_server_session');
    [...host.querySelectorAll<HTMLButtonElement>('ox-confirm-sheet button')]
      .find((each) => each.textContent?.trim() === 'Kill Session')
      ?.click();
    await fixture.whenStable();

    expect(asked).toBe(false);
    expect(calls).toContainEqual({
      cmd: 'kill_server_session',
      args: { sessionId: 'admin-1', processId: 4182 },
    });
  });

  it('only reads on a read-only connection, and says why', async () => {
    const { host, button } = await render(true);

    expect(button('Cancel Query (read-only connection)')?.disabled).toBe(true);
    expect(button('Kill Session (read-only connection)')?.disabled).toBe(true);
    expect(host.textContent).toContain('This connection is read only');
  });

  it('closes its session when the tab closes', async () => {
    const { fixture } = await render();

    fixture.destroy();

    expect(calls).toContainEqual({ cmd: 'close_session', args: { sessionId: 'admin-1' } });
  });
});
