import { ComponentFixture, TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpStatus } from '@mcp/ipc/mcp-status';
import { McpAccessService } from '@mcp/mcp-access.service';
import activityFixture from '@core/ipc/testing/fixtures/mcp-activity-entry.json';
import statusFixture from '@core/ipc/testing/fixtures/mcp-status.json';
import { AgentsPage, McpSettingsComponent } from './mcp-settings.component';

const STATUS = statusFixture[0] as McpStatus;
const ACTIVITY = activityFixture as McpActivityEntry[];

describe('McpSettingsComponent', () => {
  let fixture: ComponentFixture<McpSettingsComponent>;

  const el = (): HTMLElement => fixture.nativeElement;
  const text = (): string => el().textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...el().querySelectorAll('button')].find(
      (candidate) => candidate.textContent?.trim() === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const go = async (page: AgentsPage): Promise<void> => {
    fixture.componentRef.setInput('page', page);
    await fixture.whenStable();
    fixture.detectChanges();
  };

  /** Shows `page` the way the Settings window does, with the access service it provides. */
  async function show(page: AgentsPage): Promise<void> {
    TestBed.configureTestingModule({ providers: [McpAccessService] });
    fixture = TestBed.createComponent(McpSettingsComponent);
    await go(page);
  }

  async function open(
    status: McpStatus,
    activity: McpActivityEntry[],
    page: AgentsPage = 'connection:c1',
  ): Promise<void> {
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status') return status;
        if (cmd === 'list_mcp_activity') return activity;
        if (cmd === 'check_mcp_login') return null;
        return undefined;
      },
      { shouldMockEvents: true },
    );
    await show(page);
  }

  afterEach(async () => {
    // Destroy first: the page stops listening through the mocked event plugin.
    fixture.destroy();
    TestBed.resetTestingModule();
    await new Promise((resolve) => setTimeout(resolve));
    clearMocks();
  });

  it('shows the page it is given, one at a time', async () => {
    await open(STATUS, []);
    expect(el().querySelector('h2')?.textContent).toBe('Bookshop');
    expect(el().querySelector('app-agent-sharing')).not.toBeNull();
    expect(el().querySelector('app-mcp-install')).toBeNull();

    await go('apps');
    expect(el().querySelector('app-mcp-install')).not.toBeNull();
    expect(el().querySelector('app-agent-sharing')).toBeNull();
  });

  it('lists every agent app, added or not', async () => {
    await open(STATUS, [], 'apps');

    const names = [...el().querySelectorAll('.apps .name')].map((name) => name.textContent?.trim());
    expect(names[0]).toBe('Claude Code');
    expect(names.length).toBe(1 + STATUS.accountFolders.length + STATUS.apps.length);
  });

  it('shows what a connection hides on its page', async () => {
    await open(STATUS, [], 'connection:c2');

    expect(el().querySelector('h2')?.textContent).toBe('Production');
    expect(text()).toContain('Hides 1 table and 1 column from agents.');
  });

  it('shows the backend error the status failed with', async () => {
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status') throw { kind: 'mcpSettings', message: 'mcp.json is damaged' };
        return [];
      },
      { shouldMockEvents: true },
    );
    await show('apps');

    expect(text()).toContain('mcp.json is damaged');
  });

  it('says nothing about the activity until the log is read, then shows it in one step', async () => {
    let answer: (entries: McpActivityEntry[]) => void = () => undefined;
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status') return STATUS;
        if (cmd === 'list_mcp_activity') {
          return new Promise<McpActivityEntry[]>((resolve) => (answer = resolve));
        }
        return undefined;
      },
      { shouldMockEvents: true },
    );
    // Not `show`: waiting for the page to be stable would wait for the load this test holds back.
    TestBed.configureTestingModule({ providers: [McpAccessService] });
    fixture = TestBed.createComponent(McpSettingsComponent);
    fixture.componentRef.setInput('page', 'activity');
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve));
    fixture.detectChanges();
    expect(text()).toContain('Activity');
    expect(text()).not.toContain('No activity yet');
    expect(el().querySelectorAll('.item').length).toBe(0);

    answer(ACTIVITY);
    await fixture.whenStable();
    fixture.detectChanges();

    expect(el().querySelectorAll('.item').length).toBe(ACTIVITY.length);
    expect(text()).not.toContain('No activity yet');
  });

  it('says there is no activity yet while the server is on', async () => {
    await open(STATUS, [], 'activity');
    expect(text()).toContain('No activity yet');
    expect(text()).not.toContain('Agents are off');
  });

  it('says agents are off on each page, and asks for Apps to turn them on', async () => {
    await open({ ...STATUS, enabled: false }, []);
    expect(text()).toContain('Agents are off, so they reach no connection.');
    const asked: AgentsPage[] = [];
    fixture.componentInstance.navigate.subscribe((page) => asked.push(page));
    button('Turn Them On in Apps').click();
    expect(asked).toEqual(['apps']);

    await go('activity');
    expect(text()).toContain('Agents are off');

    await go('apps');
    expect(text()).toContain('Off. Turn it on to let agents connect.');
  });

  it('shows why the status could not be read instead of breaking', async () => {
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status' || cmd === 'list_mcp_activity') {
          throw { kind: 'transport', message: 'the backend is gone' };
        }
        return undefined;
      },
      { shouldMockEvents: true },
    );
    await show('apps');

    expect(el().querySelector('ox-error-message')).not.toBeNull();
    expect(text()).toContain('Off. Turn it on to let agents connect.');
  });

  it('finishes loading the status when a client connects meanwhile', async () => {
    let answer: (status: McpStatus) => void = () => undefined;
    mockIPC(
      (cmd) => {
        if (cmd === 'mcp_status') return new Promise<McpStatus>((resolve) => (answer = resolve));
        if (cmd === 'list_mcp_activity') return [];
        return undefined;
      },
      { shouldMockEvents: true },
    );
    TestBed.configureTestingModule({ providers: [McpAccessService] });
    fixture = TestBed.createComponent(McpSettingsComponent);
    fixture.componentRef.setInput('page', 'apps');
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve));

    await emit('mcp-clients', ['codex']);
    answer(STATUS);
    await fixture.whenStable();
    fixture.detectChanges();

    expect(text()).toContain('On. Connected: claude-code.');
  });

  it('turns the server to where the switch is, also on a second click before the answer', async () => {
    const sent: unknown[] = [];
    mockIPC(
      (cmd, args) => {
        if (cmd === 'mcp_status') return STATUS;
        if (cmd === 'list_mcp_activity') return [];
        if (cmd === 'set_mcp_enabled') {
          sent.push((args as { enabled: boolean }).enabled);
          return new Promise(() => undefined);
        }
        return undefined;
      },
      { shouldMockEvents: true },
    );
    await show('apps');
    const toggle = el().querySelector<HTMLInputElement>('#agents-server')!;

    toggle.click();
    toggle.click();
    await new Promise((resolve) => setTimeout(resolve));

    expect(sent).toEqual([false, true]);
  });

  it('shows a new tool call without reopening the page', async () => {
    await open(STATUS, [], 'activity');
    expect(el().querySelectorAll('.item').length).toBe(0);

    await emit('mcp-activity', ACTIVITY[0]);
    await fixture.whenStable();
    fixture.detectChanges();

    expect(el().querySelectorAll('.item').length).toBe(1);
    expect(text()).toContain('Ran a query');
    expect(text()).not.toContain('No activity yet');
  });

  it('filters the activity by connection and keeps live entries to that filter', async () => {
    const asked: unknown[] = [];
    mockIPC(
      (cmd, args) => {
        if (cmd === 'mcp_status') return STATUS;
        if (cmd === 'list_mcp_activity') {
          asked.push((args as { connectionId: string | null }).connectionId);
          return [];
        }
        return undefined;
      },
      { shouldMockEvents: true },
    );
    await show('activity');
    expect(asked).toEqual([null]);

    const filter = el().querySelector<HTMLSelectElement>('select[aria-label="Show activity of"]')!;
    expect(filter.options.length).toBe(1 + STATUS.connections.length);
    filter.value = 'c2';
    filter.dispatchEvent(new Event('change'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(asked).toEqual([null, 'c2']);

    await emit('mcp-activity', ACTIVITY[0]);
    await fixture.whenStable();
    fixture.detectChanges();
    expect(el().querySelectorAll('.item').length).toBe(0);

    await emit('mcp-activity', {
      ...ACTIVITY[0],
      connectionId: 'c2',
      connectionName: 'Production',
    });
    await fixture.whenStable();
    fixture.detectChanges();
    expect(el().querySelectorAll('.item').length).toBe(1);
  });

  it('shows only the blocked calls when asked', async () => {
    const blocked = { ...ACTIVITY[0], result: 'blocked' as const, message: 'Blocked' };
    await open(STATUS, [ACTIVITY[0], blocked], 'activity');
    expect(el().querySelectorAll('.item').length).toBe(2);

    el().querySelector<HTMLInputElement>('ox-segmented-control input[value="blocked"]')!.click();
    fixture.detectChanges();

    expect(el().querySelectorAll('.item').length).toBe(1);
    expect(el().querySelector('.item')?.getAttribute('data-outcome')).toBe('blocked');
  });

  it('clears the activity once asked to confirm', async () => {
    const calls: string[] = [];
    mockIPC(
      (cmd) => {
        calls.push(cmd);
        if (cmd === 'mcp_status') return STATUS;
        if (cmd === 'list_mcp_activity') return ACTIVITY;
        return undefined;
      },
      { shouldMockEvents: true },
    );
    await show('activity');
    expect(el().querySelectorAll('.item').length).toBe(ACTIVITY.length);

    button('Clear…').click();
    fixture.detectChanges();
    expect(calls).not.toContain('clear_mcp_activity');
    [...el().querySelectorAll<HTMLButtonElement>('ox-confirm-sheet button')]
      .find((candidate) => candidate.textContent?.trim() === 'Clear')!
      .click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(calls).toContain('clear_mcp_activity');
    expect(el().querySelectorAll('.item').length).toBe(0);
  });
});
