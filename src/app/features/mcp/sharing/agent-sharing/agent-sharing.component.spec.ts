import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { McpLoginPrivileges } from '@mcp/ipc/mcp-login-privileges';
import { McpConnectionRow, McpStatus } from '@mcp/ipc/mcp-status';
import statusFixture from '@core/ipc/testing/fixtures/mcp-status.json';
import { AgentSharingComponent } from './agent-sharing.component';

const STATUS = statusFixture[0] as McpStatus;
const [LOCAL, REMOTE] = STATUS.connections;

type Call = { cmd: string; args: unknown };

describe('AgentSharingComponent', () => {
  let fixture: ComponentFixture<AgentSharingComponent>;
  let calls: Call[];

  const el = (): HTMLElement => fixture.nativeElement;
  const text = (): string => el().textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...el().querySelectorAll('button')].find(
      (candidate) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const type = (selector: string, value: string): void => {
    const input = el().querySelector<HTMLInputElement>(selector)!;
    input.value = value;
    input.dispatchEvent(new Event('input'));
  };
  /** The level's radio in the segmented control. */
  const level = (value: string): HTMLInputElement =>
    el().querySelector<HTMLInputElement>(`ox-segmented-control input[value="${value}"]`)!;
  const settle = async (): Promise<void> => {
    await fixture.whenStable();
    fixture.detectChanges();
  };

  /**
   * Shows the form of `row`, alone in the status. `answers` answers commands by name with the status they
   * return; `check_mcp_login` answers `login`; the commands in `failures` reject with their error.
   */
  async function open(
    row: McpConnectionRow,
    answers: Record<string, McpConnectionRow> = {},
    login: McpLoginPrivileges | null = null,
    failures: Record<string, IpcError> = {},
  ): Promise<void> {
    calls = [];
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args });
        if (cmd === 'mcp_status') return { ...STATUS, connections: [row] };
        const failure = failures[cmd];
        if (failure) throw failure;
        if (cmd === 'check_mcp_login') return login;
        if (cmd === 'open_session') return 's1';
        if (cmd === 'load_schema') {
          return { schemas: [{ name: 'public', tables: [{ name: 'people', kind: 'table' }] }] };
        }
        const answer = answers[cmd];
        return answer ? { ...STATUS, connections: [answer] } : null;
      },
      { shouldMockEvents: true },
    );
    fixture = TestBed.createComponent(AgentSharingComponent);
    fixture.componentRef.setInput('connectionId', row.id);
    await settle();
  }

  afterEach(async () => {
    TestBed.resetTestingModule();
    await new Promise((resolve) => setTimeout(resolve));
    clearMocks();
  });

  it('checks the login of a connection agents can query, and only then', async () => {
    const login = { user: 'diego', writesRows: true, changesTables: true };
    await open(
      { ...REMOTE, mcpUser: null, access: { ...REMOTE.access, queries: 'readOnly' } },
      {},
      login,
    );
    await settle();
    expect(el().querySelector('app-mcp-login-note')?.textContent).toContain(
      'Agents log in as diego',
    );
    expect(text()).toContain('change rows and drop or alter tables');
    TestBed.resetTestingModule();

    await open({ ...LOCAL, access: { ...LOCAL.access, queries: 'off' } });
    expect(el().querySelector('app-mcp-login-note')).toBeNull();
    expect(text()).toContain('Agents log in with this connection’s own user.');
  });

  it('offers no login on a database file, which has none', async () => {
    await open({ ...LOCAL, engine: 'sqlite' });

    expect(el().querySelector('#agent-login-title')).toBeNull();
    expect(text()).not.toContain('Use a Different User…');
  });

  it('shows the separate user agents log in as while queries are off', async () => {
    await open(REMOTE);

    expect(el().querySelector('.mcp-user')?.textContent).toContain('oxbow_reader');
    expect(text()).toContain('Change User…');
    expect(text()).toContain('Remove User');
  });

  it('creates a read-only user for agents in a sheet', async () => {
    await open(LOCAL, { create_mcp_read_only_user: { ...LOCAL, mcpUser: 'oxbow_agent' } });

    button('Create Read-Only User…').click();
    fixture.detectChanges();
    button('Create User').click();
    await settle();

    expect(calls).toContainEqual({
      cmd: 'create_mcp_read_only_user',
      args: { connectionId: 'c1', user: 'oxbow_agent' },
    });
    expect(el().querySelector('ox-sheet')).toBeNull();
    expect(text()).toContain('Change User…');
  });

  it('says in the sheet why the user could not be created, and keeps the sheet open', async () => {
    const denied: IpcError = {
      kind: 'query',
      message: 'Access denied; you need the CREATE USER privilege',
      code: '1227',
    };
    await open(LOCAL, {}, null, { create_mcp_read_only_user: denied });

    button('Create Read-Only User…').click();
    fixture.detectChanges();
    button('Create User').click();
    await settle();

    expect(el().querySelector('ox-sheet')?.textContent).toContain('Access denied');
    button('Cancel').click();
    await settle();
    expect(text()).not.toContain('Access denied');
  });

  it('sets a separate user with its password, and never shows the password', async () => {
    await open(LOCAL, { set_mcp_connection_user: { ...LOCAL, mcpUser: 'reader' } });

    button('Use a Different User…').click();
    fixture.detectChanges();
    type('#c1-mcp-user', 'reader');
    type('#c1-mcp-password', 's3cret');
    button('Save').click();
    await settle();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_user',
      args: { connectionId: 'c1', user: 'reader', password: 's3cret' },
    });
    expect(el().querySelector('app-mcp-user-form')).toBeNull();
    expect(text()).not.toContain('s3cret');
  });

  it('does not send a user without a name', async () => {
    await open(LOCAL);

    button('Use a Different User…').click();
    fixture.detectChanges();
    button('Save').click();
    await settle();

    expect(calls.map((call) => call.cmd)).not.toContain('set_mcp_connection_user');
    expect(text()).toContain('Enter the database user agents log in as.');
  });

  it('removes the separate user', async () => {
    await open(REMOTE, { clear_mcp_connection_user: { ...REMOTE, mcpUser: null } });

    button('Remove User').click();
    await settle();

    expect(calls).toContainEqual({
      cmd: 'clear_mcp_connection_user',
      args: { connectionId: 'c2' },
    });
    expect(el().querySelector('.mcp-user')).toBeNull();
  });

  it('says what a connection hides, and offers hiding only once it is shared', async () => {
    await open(REMOTE);
    expect(text()).toContain('Hides 1 table and 1 column from agents.');
    expect(button('Hide…').disabled).toBe(true);
    TestBed.resetTestingModule();

    await open(LOCAL);
    expect(text()).toContain('Agents see every table and column.');
    expect(button('Hide…').disabled).toBe(false);
  });

  it('saves the hidden tables and columns, and goes from the note to the user form', async () => {
    const hidden = { tables: [{ schema: 'public', table: 'people' }], columns: [] };
    await open(LOCAL, { set_mcp_hidden: { ...LOCAL, hidden } });

    button('Hide…').click();
    await settle();
    el().querySelector<HTMLInputElement>('app-mcp-hidden-form input[type="checkbox"]')!.click();
    fixture.detectChanges();
    button('Save').click();
    await settle();

    expect(calls).toContainEqual({ cmd: 'set_mcp_hidden', args: { connectionId: 'c1', hidden } });
    expect(el().querySelector('app-mcp-hidden-form')).toBeNull();
    expect(text()).toContain('Hides 1 table from agents.');

    button('Hide…').click();
    await settle();
    el().querySelector<HTMLButtonElement>('app-mcp-hidden-form .note button')!.click();
    fixture.detectChanges();
    expect(el().querySelector('app-mcp-hidden-form')).toBeNull();
    expect(el().querySelector('app-mcp-user-form')).not.toBeNull();
  });

  it('asks before Read & Write on a connection that is not on this computer', async () => {
    const remote = { ...REMOTE, protected: false, mcpUser: null };
    await open(remote, {
      set_mcp_connection_access: {
        ...remote,
        access: { schema: true, queries: 'readWrite', changes: 'reviewInOxbow', editor: false },
      },
    });

    level('readWrite').click();
    fixture.detectChanges();
    expect(calls.map((call) => call.cmd)).not.toContain('set_mcp_connection_access');
    const sheet = el().querySelector('ox-confirm-sheet')!;
    expect(sheet.textContent).toContain('Let agents change data on “Production”?');
    [...sheet.querySelectorAll('button')]
      .find((candidate) => candidate.textContent?.includes('Allow Writes'))!
      .click();
    await settle();

    expect(el().querySelector('ox-confirm-sheet')).toBeNull();
    // Sharing it starts from what is safe for it: changes go to review, the editor stays off.
    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c2',
        access: { schema: true, queries: 'readWrite', changes: 'reviewInOxbow', editor: false },
      },
    });
    expect(level('readWrite').checked).toBe(true);
  });

  it('keeps the access when the user cancels Read & Write', async () => {
    await open({
      ...REMOTE,
      protected: false,
      access: { schema: true, queries: 'readOnly', changes: 'off', editor: false },
    });

    level('readWrite').click();
    fixture.detectChanges();
    [...el().querySelectorAll('ox-confirm-sheet button')]
      .find((candidate) => candidate.textContent?.trim() === 'Cancel')!
      .dispatchEvent(new MouseEvent('click'));
    fixture.detectChanges();

    expect(el().querySelector('ox-confirm-sheet')).toBeNull();
    expect(level('readOnly').checked).toBe(true);
    expect(calls.map((call) => call.cmd)).not.toContain('set_mcp_connection_access');
  });

  it('moves between levels in place, keeping proposed changes and the editor', async () => {
    const shared = {
      ...LOCAL,
      access: { schema: true, queries: 'readOnly', changes: 'reviewInOxbow', editor: true },
    } as const;
    await open(shared, {
      set_mcp_connection_access: { ...shared, access: { ...shared.access, queries: 'off' } },
    });

    level('schemaOnly').click();
    await settle();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c1',
        access: { schema: true, queries: 'off', changes: 'reviewInOxbow', editor: true },
      },
    });
    expect(level('schemaOnly').checked).toBe(true);
    expect(text()).toContain('Only the structure, no rows.');
  });

  it('spells out what the level allows', async () => {
    await open(LOCAL);
    expect(text()).toContain('In a transaction that is rolled back.');
    expect(text()).toContain('Blocked, and logged in Activity.');
    TestBed.resetTestingModule();

    await open({ ...LOCAL, access: { ...LOCAL.access, changes: 'reviewInOxbow' } });
    expect(text()).toContain('Wait in your grid for Save.');
  });

  it('offers Review in Oxbow for changes, apart from the queries', async () => {
    await open(LOCAL, {
      set_mcp_connection_access: {
        ...LOCAL,
        access: { ...LOCAL.access, changes: 'reviewInOxbow' },
      },
    });

    el().querySelector<HTMLInputElement>('#agent-changes')!.click();
    await settle();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c1',
        access: { schema: true, queries: 'readOnly', changes: 'reviewInOxbow', editor: false },
      },
    });
    expect(el().querySelector<HTMLInputElement>('#agent-changes')!.checked).toBe(true);
    expect(level('readOnly').checked).toBe(true);
  });

  it('says a separate user needs write grants on a Read & Write connection', async () => {
    await open({
      ...REMOTE,
      access: { schema: true, queries: 'readWrite', changes: 'off', editor: false },
    });
    expect(el().querySelector('.grants')?.textContent).toContain(
      'needs INSERT, UPDATE and DELETE grants',
    );
    TestBed.resetTestingModule();

    await open({
      ...REMOTE,
      access: { schema: true, queries: 'readOnly', changes: 'off', editor: false },
    });
    expect(el().querySelector('.grants')).toBeNull();
  });
});
