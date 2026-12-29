import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { McpStatus } from '@mcp/ipc/mcp-status';
import statusFixture from '@core/ipc/testing/fixtures/mcp-status.json';
import { McpInstallComponent } from './mcp-install.component';

const STATUS = statusFixture[0] as McpStatus;
const NONE: McpStatus = {
  ...STATUS,
  claudeCode: 'notRegistered',
  accountFolders: [],
  apps: [
    { app: 'claudeDesktop', registration: 'notRegistered' },
    { app: 'cursor', registration: 'notRegistered' },
    { app: 'codex', registration: 'notRegistered' },
    { app: 'windsurf', registration: 'notRegistered' },
    { app: 'antigravity', registration: 'notRegistered' },
    { app: 'geminiCli', registration: 'notRegistered' },
  ],
};

describe('McpInstallComponent', () => {
  let fixture: ComponentFixture<McpInstallComponent>;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let registered: number;
  /** The items of the native menu last shown. */
  let menu: readonly NativeMenuItem[];

  beforeEach(() => {
    menu = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: NativeMenuIpcService,
          useValue: {
            popup: (items: readonly NativeMenuItem[]) => {
              menu = items;
              return Promise.resolve();
            },
          },
        },
      ],
    });
  });

  /** Chooses `text` in the native menu last shown. */
  const choose = (text: string): void => {
    const item = menu.find((candidate) => candidate.kind === 'item' && candidate.text === text);
    if (item?.kind !== 'item') throw new Error(`no menu item "${text}"`);
    item.choose();
  };

  const text = (): string => fixture.nativeElement.textContent ?? '';
  const button = (label: string): HTMLButtonElement => {
    const found = [...fixture.nativeElement.querySelectorAll('button')].find(
      (candidate: HTMLButtonElement) =>
        candidate.textContent?.trim() === label || candidate.getAttribute('aria-label') === label,
    );
    if (!found) throw new Error(`no button "${label}"`);
    return found;
  };
  const settle = async (): Promise<void> => {
    await fixture.whenStable();
    fixture.detectChanges();
  };

  /** `picked`: the folder the native panel answers with, null when the user cancels it. */
  async function render(
    status: McpStatus,
    fail?: unknown,
    picked: string | null = null,
  ): Promise<void> {
    calls = [];
    registered = 0;
    mockIPC((cmd, args) => {
      if (cmd === 'plugin:dialog|open') return picked;
      calls.push({ cmd, args });
      if (fail !== undefined && cmd !== 'mcp_status') throw fail;
      return undefined;
    });
    fixture = TestBed.createComponent(McpInstallComponent);
    fixture.componentRef.setInput('status', status);
    fixture.componentInstance.registered.subscribe(() => registered++);
    await settle();
  }

  /** The text of each row, spaces collapsed. */
  const rows = (): string[] =>
    [...fixture.nativeElement.querySelectorAll('.app')].map((row: Element) =>
      (row.textContent ?? '').replace(/\s+/g, ' ').trim(),
    );

  afterEach(() => {
    clearMocks();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('lists every app, with what it has and one button for it', async () => {
    await render({
      ...NONE,
      claudeCode: 'registered',
      apps: [
        { app: 'claudeDesktop', registration: 'outOfDate' },
        { app: 'cursor', registration: 'notRegistered' },
        { app: 'codex', registration: 'registered' },
        { app: 'windsurf', registration: 'notRegistered' },
        { app: 'antigravity', registration: 'notRegistered' },
        { app: 'geminiCli', registration: 'notRegistered' },
      ],
    });

    expect(rows()).toEqual([
      'Claude Code Added Remove',
      'Claude Desktop Points to an old copy of Oxbow Repair',
      'Cursor Not added Add',
      'Codex Added Remove',
      'Windsurf Not added Add',
      'Antigravity Not added Add',
      'Gemini CLI Not added Add',
    ]);
  });

  it('adds Oxbow to Claude Code and says new sessions will see it', async () => {
    await render(NONE);

    button('Add Oxbow to Claude Code').click();
    await settle();

    expect(calls).toEqual([{ cmd: 'add_mcp_to_claude_code', args: { folder: null } }]);
    expect(rows()[0]).toContain('New Claude Code sessions will see it.');
    expect(registered).toBe(1);
  });

  it('adds Oxbow to an app by its config file, saying when the app notices', async () => {
    await render(NONE);

    button('Add Oxbow to Antigravity').click();
    await settle();
    button('Add Oxbow to Cursor').click();
    await settle();

    expect(calls).toEqual([
      { cmd: 'add_mcp_to_app', args: { app: 'antigravity', folder: null } },
      { cmd: 'add_mcp_to_app', args: { app: 'cursor', folder: null } },
    ]);
    expect(rows()[5]).toContain('Restart Antigravity to see it.');
    expect(rows()[2]).toContain('Reload the Cursor window to see it.');
  });

  it('takes Oxbow out of Claude Code and of an app', async () => {
    await render({
      ...NONE,
      claudeCode: 'registered',
      apps: [{ app: 'codex', registration: 'registered' }],
    });

    button('Remove Oxbow from Claude Code').click();
    await settle();
    button('Remove Oxbow from Codex').click();
    await settle();

    expect(calls.map((call) => call.cmd)).toEqual([
      'remove_mcp_from_claude_code',
      'remove_mcp_from_app',
    ]);
    expect(calls[1].args).toEqual({ app: 'codex', folder: null });
    expect(rows()[1]).toContain('New Codex sessions won’t see it.');
    expect(registered).toBe(2);
  });

  it('repairs an app that points to an old copy with the same add command', async () => {
    await render({
      ...NONE,
      apps: [{ app: 'claudeDesktop', registration: 'outOfDate' }],
    });

    button('Repair Oxbow in Claude Desktop').click();
    await settle();

    expect(calls).toEqual([
      { cmd: 'add_mcp_to_app', args: { app: 'claudeDesktop', folder: null } },
    ]);
  });

  it('offers the terminal command whether or not Claude Code has Oxbow', async () => {
    await render(NONE);
    expect(button('Copy the Terminal Command')).toBeTruthy();

    await render({ ...NONE, claudeCode: 'registered' });
    expect(button('Copy the Terminal Command')).toBeTruthy();
  });

  it('lists another Claude Code account under its folder, with its own command', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    const claudeAccount = STATUS.accountFolders[0];
    await render({ ...NONE, accountFolders: [claudeAccount] });

    expect(rows()[1]).toBe('Claude Code .claude-work Not added Add');
    const copies = fixture.nativeElement.querySelectorAll(
      '[aria-label="Copy the Terminal Command"]',
    );
    (copies[1] as HTMLButtonElement).click();
    await settle();
    expect(writeText).toHaveBeenCalledWith(claudeAccount.command);
  });

  it('lists the other accounts of Codex and Gemini CLI under their app, without a command', async () => {
    await render({
      ...NONE,
      accountFolders: [
        {
          client: 'geminiCli',
          folder: '/home/me/gemini-work',
          command: null,
          registration: 'notRegistered',
        },
        {
          client: 'codex',
          folder: '/home/me/.codex-work',
          command: null,
          registration: 'registered',
        },
      ],
    });

    expect(rows()).toEqual([
      'Claude Code Not added Add',
      'Claude Desktop Not added Add',
      'Cursor Not added Add',
      'Codex Not added Add',
      'Codex .codex-work Added Remove',
      'Windsurf Not added Add',
      'Antigravity Not added Add',
      'Gemini CLI Not added Add',
      'Gemini CLI gemini-work Not added Add',
    ]);
    expect(
      fixture.nativeElement.querySelectorAll('[aria-label="Copy the Terminal Command"]').length,
    ).toBe(1);
  });

  it('adds, removes and forgets another account by its folder', async () => {
    const folder = '/home/me/.codex-work';
    const account = { client: 'codex' as const, folder, command: null };
    await render({ ...NONE, accountFolders: [{ ...account, registration: 'notRegistered' }] });

    button('Add Oxbow to Codex in .codex-work').click();
    await settle();
    button('Forget This Folder').click();
    await settle();

    expect(calls).toEqual([
      { cmd: 'add_mcp_to_app', args: { app: 'codex', folder } },
      { cmd: 'remove_mcp_from_app', args: { app: 'codex', folder } },
    ]);

    await render({ ...NONE, accountFolders: [{ ...account, registration: 'registered' }] });
    button('Remove Oxbow from Codex in .codex-work').click();
    await settle();
    expect(calls).toEqual([{ cmd: 'remove_mcp_from_app', args: { app: 'codex', folder } }]);
  });

  it('offers Claude Code, Codex and Gemini CLI for another account', async () => {
    await render(NONE);

    button('Add Another Account…').click();

    expect(menu.map((item) => (item.kind === 'item' ? item.text : item.kind))).toEqual([
      'Claude Code…',
      'Codex…',
      'Gemini CLI…',
    ]);
  });

  it('asks for the folder of another account and adds Oxbow to it with its client', async () => {
    await render(NONE, undefined, '/Users/me/.claude-work');
    button('Add Another Account…').click();
    choose('Claude Code…');
    // The panel's plugin loads on first use, so the call comes a few turns later
    await vi.waitFor(() => expect(registered).toBe(1));

    await render(NONE, undefined, '/Users/me/gemini-work');
    button('Add Another Account…').click();
    choose('Gemini CLI…');
    await vi.waitFor(() => expect(registered).toBe(1));

    expect(calls).toEqual([
      { cmd: 'add_mcp_to_app', args: { app: 'geminiCli', folder: '/Users/me/gemini-work' } },
    ]);
  });

  it('does nothing when the folder panel is cancelled', async () => {
    await render(NONE, undefined, null);

    button('Add Another Account…').click();
    choose('Codex…');
    await vi.waitFor(() => expect(button('Add Another Account…').disabled).toBe(false));
    await settle();

    expect(calls).toEqual([]);
    expect(registered).toBe(0);
  });

  it('explains that the default folder of a client is already covered', async () => {
    await render(NONE, { kind: 'defaultAccountFolder', client: 'codex' }, '/Users/me/.codex');

    button('Add Another Account…').click();
    choose('Codex…');
    await vi.waitFor(async () => {
      await settle();
      expect(text()).toContain('That folder is Codex’s own.');
      expect(text()).toContain('CODEX_HOME');
    });
  });

  /** The main Claude Code row's copy button, whatever it says right now. */
  const copyButton = (): HTMLButtonElement =>
    fixture.nativeElement.querySelector('.app .actions button[oxIconButton]');
  /** Whether a copy button shows its check, labeled Copied. */
  const showsCopied = (): boolean =>
    copyButton().getAttribute('aria-label') === 'Copied' &&
    copyButton().querySelector('svg[lucideCheck]') !== null;

  it('confirms copying only after success, with a check, and keeps it while clicks repeat', async () => {
    let finishCopy!: () => void;
    const pending = new Promise<void>((resolve) => {
      finishCopy = resolve;
    });
    const writeText = vi.fn().mockReturnValueOnce(pending).mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    await render(NONE);
    vi.useFakeTimers();
    copyButton().click();
    await vi.advanceTimersByTimeAsync(1);
    await fixture.whenStable();
    expect(showsCopied()).toBe(false);
    expect(copyButton().disabled).toBe(true);
    finishCopy();
    await vi.advanceTimersByTimeAsync(1);
    await fixture.whenStable();
    expect(writeText).toHaveBeenCalledWith(NONE.claudeCodeCommand);
    expect(showsCopied()).toBe(true);
    expect(text()).not.toContain('Copied');
    expect(registered).toBe(0);
    await vi.advanceTimersByTimeAsync(700);
    copyButton().click();
    await vi.advanceTimersByTimeAsync(1);
    await fixture.whenStable();
    await vi.advanceTimersByTimeAsync(600);
    await fixture.whenStable();
    expect(showsCopied()).toBe(true);
    await vi.advanceTimersByTimeAsync(500);
    await fixture.whenStable();
    expect(showsCopied()).toBe(false);
  });

  it('shows a clipboard error and lets the user retry', async () => {
    const writeText = vi
      .fn()
      .mockRejectedValueOnce(new Error('denied'))
      .mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    await render(NONE);
    copyButton().click();
    await settle();
    expect(text()).toContain('Couldn’t copy the command. Try again.');
    expect(showsCopied()).toBe(false);
    copyButton().click();
    await settle();
    expect(showsCopied()).toBe(true);
    expect(text()).not.toContain('Couldn’t copy');
    fixture.destroy();
  });

  it('shows why an app could not be updated', async () => {
    await render(NONE, { kind: 'mcpAppFailed', app: 'codex', message: 'not valid TOML' });

    button('Add Oxbow to Codex').click();
    await settle();

    expect(text()).toContain('Codex’s settings couldn’t be updated.');
    expect(text()).toContain('not valid TOML');
    expect(rows()[3]).toBe('Codex Not added Add');
    expect(registered).toBe(0);
  });

  it('gives the command to run when Claude Code is not where Oxbow looks', async () => {
    await render(
      { ...NONE, claudeCode: 'registered' },
      { kind: 'claudeCodeNotFound', command: 'claude mcp remove --scope user oxbow' },
    );

    button('Remove Oxbow from Claude Code').click();
    await settle();

    expect(text()).toContain('Run this in a terminal:');
    expect(text()).toContain('claude mcp remove --scope user oxbow');
  });
});
