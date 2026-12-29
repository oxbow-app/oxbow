import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { AdminOptions } from '@server-admin/ipc/admin-options';
import { UserGrant } from '@server-admin/ipc/grant-scope';
import { ServerUser } from '@server-admin/ipc/server-user';
import { adminTestConnection } from '@server-admin/testing/admin-test-connection';
import { SessionStateService } from '@session/session-state.service';
import { UsersTabComponent } from './users-tab.component';

const USERS: ServerUser[] = [
  { name: 'app', host: null, canLogin: true, attributes: ['Create Databases'], memberOf: [] },
  { name: 'readers', host: null, canLogin: false, attributes: [], memberOf: [] },
];
const GRANTS: UserGrant[] = [
  { scope: { kind: 'database', database: 'shop' }, privileges: ['CONNECT', 'CREATE'] },
  { scope: { kind: 'table', schema: 'public', table: 'orders' }, privileges: ['SELECT'] },
];
const OPTIONS: AdminOptions = {
  encodings: ['UTF8'],
  databaseOwner: true,
  userHosts: false,
  scopes: [{ scope: 'database', privileges: ['CONNECT'] }],
};

describe('UsersTabComponent', () => {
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
        case 'admin_options':
          return OPTIONS;
        case 'list_server_users':
          return USERS;
        case 'list_user_grants':
          return GRANTS;
        default:
          return null;
      }
    });
    await TestBed.inject(SessionStateService).connect(adminTestConnection(readOnly));
    const fixture = TestBed.createComponent(UsersTabComponent);
    await fixture.whenStable();
    fixture.detectChanges();
    const host: HTMLElement = fixture.nativeElement;
    const button = (label: string) =>
      [...host.querySelectorAll<HTMLButtonElement>('button')].find(
        (each) => each.textContent?.trim() === label,
      );
    return { fixture, host, button };
  }

  afterEach(() => clearMocks());

  it('lists the users and the first one’s privileges by scope', async () => {
    const { host } = await render();

    const names = [...host.querySelectorAll('[role="option"]')].map((row) =>
      row.textContent?.trim(),
    );
    expect(names).toEqual(['app', 'readers']);
    expect(calls).toContainEqual({
      cmd: 'list_user_grants',
      args: { sessionId: 'admin-1', user: { name: 'app', host: null } },
    });
    const rows = [...host.querySelectorAll('tbody tr')].map((row) =>
      [...row.querySelectorAll('td')].slice(0, 2).map((cell) => cell.textContent?.trim()),
    );
    expect(rows).toEqual([
      ['Database shop', 'CONNECT, CREATE'],
      ['Table public.orders', 'SELECT'],
    ]);
  });

  it('shows a revoke’s SQL before running it', async () => {
    const { fixture, host, button } = await render();

    button('Revoke…')?.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(host.querySelector('app-revoke-sheet')).not.toBeNull();
    expect(calls).toContainEqual({
      cmd: 'preview_user_change',
      args: {
        sessionId: 'admin-1',
        change: {
          kind: 'revoke',
          user: { name: 'app', host: null },
          scope: { kind: 'database', database: 'shop' },
          privileges: ['CONNECT', 'CREATE'],
        },
      },
    });
    expect(calls.some((call) => call.cmd === 'apply_user_change')).toBe(false);
  });

  it('changes nothing on a read-only connection, and says why', async () => {
    const { host, button } = await render(true);

    expect(button('New User…')?.disabled).toBe(true);
    expect(button('Grant…')?.disabled).toBe(true);
    expect(button('Revoke…')?.disabled).toBe(true);
    expect(host.textContent).toContain('This connection is read only');
  });
});
