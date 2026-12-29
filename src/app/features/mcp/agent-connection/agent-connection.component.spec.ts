import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpStatus } from '@mcp/ipc/mcp-status';
import activityFixture from '@core/ipc/testing/fixtures/mcp-activity-entry.json';
import statusFixture from '@core/ipc/testing/fixtures/mcp-status.json';
import { AgentConnectionComponent } from './agent-connection.component';

const STATUS = statusFixture[0] as McpStatus;
const ACTIVITY = activityFixture as McpActivityEntry[];

describe('AgentConnectionComponent', () => {
  let fixture: ComponentFixture<AgentConnectionComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];

  const el = (): HTMLElement => fixture.nativeElement;
  const text = (): string => el().textContent ?? '';
  /** The level's radio in the sharing form's segmented control. */
  const level = (value: string): HTMLInputElement =>
    el().querySelector<HTMLInputElement>(`ox-segmented-control input[value="${value}"]`)!;
  /** Connection c2, shared and protected: the switches show once a connection is shared. */
  const sharedProtected = (): McpStatus => ({
    ...STATUS,
    connections: STATUS.connections.map((row) =>
      row.id === 'c2' ? { ...row, access: { ...row.access, schema: true } } : row,
    ),
  });

  async function open(connectionId: string, status: McpStatus = STATUS): Promise<void> {
    calls = [];
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args });
        if (cmd === 'mcp_status' || cmd === 'set_mcp_connection_access') return status;
        if (cmd === 'list_mcp_activity') return ACTIVITY.slice(0, 2);
        return undefined;
      },
      { shouldMockEvents: true },
    );
    fixture = TestBed.createComponent(AgentConnectionComponent);
    fixture.componentRef.setInput('connectionId', connectionId);
    await fixture.whenStable();
    fixture.detectChanges();
  }

  afterEach(async () => {
    // Tear down the root services too while the mocked event plugin is there: they stop listening on destroy.
    TestBed.resetTestingModule();
    await new Promise((resolve) => setTimeout(resolve));
    clearMocks();
  });

  it('shows what the connection shares and only its calls', async () => {
    await open('c1');

    expect(level('readOnly').checked).toBe(true);
    expect(calls).toContainEqual({ cmd: 'list_mcp_activity', args: { connectionId: 'c1' } });
    expect(el().querySelectorAll('app-mcp-activity-list li')).toHaveLength(2);
    expect(text()).not.toContain('on Bookshop');
  });

  it('changes the queries of the connection in place', async () => {
    await open('c1');

    level('schemaOnly').click();
    await fixture.whenStable();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c1',
        access: { schema: true, queries: 'off', changes: 'off', editor: false },
      },
    });
  });

  it('asks before letting agents write on a connection that is not on this Mac', async () => {
    const [local] = STATUS.connections;
    await open('c1', { ...STATUS, connections: [{ ...local, local: false, protected: false }] });

    level('readWrite').click();
    fixture.detectChanges();

    expect(text()).toContain('Let agents change data on “Bookshop”?');
    expect(calls.some(({ cmd }) => cmd === 'set_mcp_connection_access')).toBe(false);
  });

  it('protects the connection from agents’ writes', async () => {
    await open('c1');

    el().querySelector<HTMLInputElement>('#agent-protected')!.click();
    await fixture.whenStable();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_protected',
      args: { connectionId: 'c1', protected: true },
    });
  });

  it('lets agents open SQL in the editor', async () => {
    await open('c1');

    el().querySelector<HTMLInputElement>('#agent-editor')!.click();
    await fixture.whenStable();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c1',
        access: { schema: true, queries: 'readOnly', changes: 'off', editor: true },
      },
    });
  });

  it('offers no editor on a protected connection', async () => {
    await open('c2', sharedProtected());

    expect(el().querySelector<HTMLInputElement>('#agent-editor')!.disabled).toBe(true);
  });

  it('offers no Read & Write on a protected connection and says why', async () => {
    await open('c2', sharedProtected());

    expect(level('readWrite').disabled).toBe(true);
    expect(el().querySelector<HTMLInputElement>('#agent-protected')!.checked).toBe(true);
    expect(text()).toContain('Agents never change rows on a protected connection');
  });

  it('says when agents are off and turns them on in place', async () => {
    await open('c1', { ...STATUS, enabled: false });

    expect(text()).toContain('Agents are off for every connection');
    el().querySelector<HTMLInputElement>('#agent-server')!.click();
    await fixture.whenStable();

    expect(calls).toContainEqual({ cmd: 'set_mcp_enabled', args: { enabled: true } });
  });

  it('shares a remote connection at Schema Only with changes sent for review', async () => {
    const [local] = STATUS.connections;
    const remote = {
      ...local,
      local: false,
      access: { schema: false, queries: 'off' as const, changes: 'off' as const, editor: false },
    };
    await open('c1', { ...STATUS, connections: [remote] });

    level('schemaOnly').click();
    await fixture.whenStable();

    expect(calls).toContainEqual({
      cmd: 'set_mcp_connection_access',
      args: {
        connectionId: 'c1',
        access: { schema: true, queries: 'off', changes: 'reviewInOxbow', editor: false },
      },
    });
  });

  it('clears only this connection’s activity', async () => {
    await open('c1');

    [...el().querySelectorAll('button')]
      .find((each) => each.textContent?.trim() === 'Clear…')!
      .click();
    fixture.detectChanges();
    expect(calls).not.toContainEqual({ cmd: 'clear_mcp_activity', args: { connectionId: 'c1' } });
    [...el().querySelectorAll<HTMLButtonElement>('ox-confirm-sheet button')]
      .find((each) => each.textContent?.trim() === 'Clear')!
      .click();
    await fixture.whenStable();

    expect(calls).toContainEqual({ cmd: 'clear_mcp_activity', args: { connectionId: 'c1' } });
  });
});
