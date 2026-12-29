import {
  Component,
  DestroyRef,
  ElementRef,
  computed,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import {
  LucideCheck,
  LucideCircleCheck,
  LucideCopy,
  LucideTriangleAlert,
  LucideX,
} from '@lucide/angular';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { AccountClient } from '@core/ipc/common/account-client';
import { ACCOUNT_CLIENT_DETAILS } from '@core/ipc/common/account-client-details';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { McpApp } from '@core/ipc/common/mcp-app';
import { MCP_APP_NAMES } from '@core/ipc/common/mcp-app-names';
import { McpRegistration } from '@mcp/ipc/mcp-registration';
import { McpAccountFolder, McpStatus } from '@mcp/ipc/mcp-status';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/** A client Oxbow registers itself with: Claude Code through its CLI, the others by their config file. */
type Client = 'claudeCode' | McpApp;

/** What was just done to a client in this pane, to say what the app needs to notice it. */
type Done = 'added' | 'removed';

/** One row of the list. */
type AppRow = {
  /** Tells rows apart: the client, and for another account its folder too. */
  readonly key: string;
  readonly client: Client;
  readonly name: string;
  /** The folder of another account (where its variable points); null for the default accounts. */
  readonly folder: string | null;
  /** The folder's own name, shown under the app's. */
  readonly folderName: string | null;
  /** The row's name for its buttons' labels: "Codex in .codex-work" for another account. */
  readonly label: string;
  /** The terminal command that adds Oxbow, on Claude Code's rows. */
  readonly command: string | null;
  readonly registration: McpRegistration;
  /** What the app needs after an Add or Remove done here; null otherwise. */
  readonly note: string | null;
};

const NAMES: Readonly<Record<Client, string>> = { claudeCode: 'Claude Code', ...MCP_APP_NAMES };

/** The apps whose logo is one color, drawn in the text color so it reads in both themes. */
const MONO_LOGOS: ReadonlySet<Client> = new Set<Client>(['codex', 'cursor', 'windsurf']);

/** How each app picks up a change to its config: some only when they start. */
const NOTICES: Readonly<Record<Client, string>> = {
  claudeCode: 'new Claude Code sessions',
  claudeDesktop: 'restart Claude Desktop',
  cursor: 'reload the Cursor window',
  codex: 'new Codex sessions',
  windsurf: 'restart Windsurf',
  antigravity: 'restart Antigravity',
  geminiCli: 'new Gemini CLI sessions',
};

/** "Restart Claude Desktop to see it.", "Restart Claude Desktop to apply." or "New Codex sessions won’t see it." */
function noteFor(client: Client, done: Done): string {
  const notice = NOTICES[client];
  const sessions = notice.startsWith('new ');
  const subject = notice.charAt(0).toUpperCase() + notice.slice(1);
  if (done === 'added') {
    return sessions ? `${subject} will see it.` : `${subject} to see it.`;
  }
  return sessions ? `${subject} won’t see it.` : `${subject} to apply.`;
}

/** The row key of another account. */
function folderKey(client: AccountClient, folder: string): string {
  return `${client}:${folder}`;
}

/** The clients the Add Another Account… menu offers, in its order. */
const ACCOUNT_CLIENTS: readonly AccountClient[] = ['claudeCode', 'codex', 'geminiCli'];

/** The rows of `client`'s other accounts, in the order they were added. */
function accountRows(
  accounts: readonly McpAccountFolder[],
  client: AccountClient,
): Omit<AppRow, 'name' | 'label' | 'note'>[] {
  return accounts
    .filter((account) => account.client === client)
    .map(({ folder, command, registration }) => ({
      key: folderKey(client, folder),
      client,
      folder,
      folderName: lastPart(folder),
      command,
      registration,
    }));
}

/** The last part of a path, on any system: `.claude-work` for `/Users/me/.claude-work`. */
function lastPart(path: string): string {
  return (
    path
      .split(/[\\/]/)
      .filter((part) => part !== '')
      .at(-1) ?? path
  );
}

/**
 * The agent apps Oxbow can register itself with, one row each and always all of them: whether the app has
 * Oxbow, and one button that adds it, takes it out, or repairs a registration that points at an old copy of
 * the app. Claude Code, Codex and Gemini CLI can have more rows, one per account kept in a folder of its own
 * (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GEMINI_CLI_HOME`), added with Add Another Account… and listed under their
 * app. Claude Code's rows also copy their terminal command, to run it by hand, for instance through a shell
 * alias for another account.
 */
@Component({
  selector: 'app-mcp-install',
  imports: [
    ButtonComponent,
    ErrorMessageComponent,
    IconButtonComponent,
    LucideCircleCheck,
    LucideCopy,
    LucideCheck,
    LucideTriangleAlert,
    LucideX,
  ],
  templateUrl: './mcp-install.component.html',
  styleUrl: './mcp-install.component.css',
})
export class McpInstallComponent {
  private readonly ipc = inject(McpIpcService);
  private readonly monoLogos = MONO_LOGOS;
  private readonly dialogs = inject(DialogIpcService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly addAccountButton = viewChild.required('addAccount', {
    read: ElementRef<HTMLElement>,
  });
  private readonly destroyRef = inject(DestroyRef);
  /** The row whose command was just copied. */
  private readonly copied = signal<string | null>(null);
  private readonly copying = signal(false);
  private readonly copyError = signal<string | null>(null);
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    this.destroyRef.onDestroy(() => clearTimeout(this.copiedTimer));
  }

  readonly status = input.required<McpStatus>();
  /** A registration changed: the status is stale. */
  readonly registered = output<void>();

  /** The row being changed right now; every button waits for it. */
  private readonly working = signal<string | null>(null);
  /** What this pane did to each row, for its note. */
  private readonly done = signal<ReadonlyMap<string, Done>>(new Map());
  private readonly error = signal<ErrorDescription | null>(null);

  /**
   * Claude Code first, then the apps in the order the backend lists them, each followed by its other accounts.
   */
  private readonly rows = computed<readonly AppRow[]>(() => {
    const status = this.status();
    const done = this.done();
    const accounts = status.accountFolders;
    const rows: readonly Omit<AppRow, 'name' | 'label' | 'note'>[] = [
      {
        key: 'claudeCode',
        client: 'claudeCode',
        folder: null,
        folderName: null,
        command: status.claudeCodeCommand,
        registration: status.claudeCode,
      },
      ...accountRows(accounts, 'claudeCode'),
      ...status.apps.flatMap(({ app, registration }) => [
        {
          key: app,
          client: app as Client,
          folder: null,
          folderName: null,
          command: null,
          registration,
        },
        ...(app === 'codex' || app === 'geminiCli' ? accountRows(accounts, app) : []),
      ]),
    ];
    return rows.map((row) => {
      const action = done.get(row.key);
      const name = NAMES[row.client];
      return {
        ...row,
        name,
        label: row.folderName === null ? name : `${name} in ${row.folderName}`,
        note: action === undefined ? null : noteFor(row.client, action),
      };
    });
  });

  /** Writes the registration, or writes it again with this app's current bridge path (Repair). */
  private add(row: AppRow): Promise<void> {
    const { client, folder } = row;
    return this.run(row.key, 'added', () =>
      client === 'claudeCode'
        ? this.ipc.addToClaudeCode(folder ?? undefined)
        : this.ipc.addToApp(client, folder ?? undefined),
    );
  }

  /** Takes Oxbow out; another account also leaves the list. */
  private remove(row: AppRow): Promise<void> {
    const { client, folder } = row;
    return this.run(row.key, 'removed', () =>
      client === 'claudeCode'
        ? this.ipc.removeFromClaudeCode(folder ?? undefined)
        : this.ipc.removeFromApp(client, folder ?? undefined),
    );
  }

  /** Shows the clients that can have another account under the Add Another Account… button. */
  private chooseAccountClient(): void {
    const box = this.addAccountButton().nativeElement.getBoundingClientRect();
    void this.menus.popup(
      ACCOUNT_CLIENTS.map((client) => ({
        kind: 'item' as const,
        text: `${ACCOUNT_CLIENT_DETAILS[client].name}…`,
        choose: () => void this.addAccount(client),
      })),
      { x: box.left, y: box.bottom },
    );
  }

  /** Asks for the folder of another account of `client`, and adds Oxbow to it. */
  private async addAccount(client: AccountClient): Promise<void> {
    let folder: string | null;
    try {
      folder = await this.dialogs.openFolder(
        `Choose the folder ${ACCOUNT_CLIENT_DETAILS[client].variable} points to`,
      );
    } catch (error) {
      this.error.set(describeIpcError(toIpcError(error)));
      return;
    }
    if (folder === null || this.destroyRef.destroyed) return;
    const chosen = folder;
    await this.run(folderKey(client, chosen), 'added', () =>
      client === 'claudeCode'
        ? this.ipc.addToClaudeCode(chosen)
        : this.ipc.addToApp(client, chosen),
    );
  }

  private async copyCommand(row: AppRow): Promise<void> {
    if (this.copying() || row.command === null) return;
    clearTimeout(this.copiedTimer);
    this.copied.set(null);
    this.copyError.set(null);
    this.copying.set(true);
    try {
      await navigator.clipboard.writeText(row.command);
      if (this.destroyRef.destroyed) return;
      this.copied.set(row.key);
      this.copiedTimer = setTimeout(() => this.copied.set(null), 1000);
    } catch {
      if (!this.destroyRef.destroyed) {
        this.copyError.set('Couldn’t copy the command. Try again.');
      }
    } finally {
      this.copying.set(false);
    }
  }

  private async run(key: string, done: Done, action: () => Promise<void>): Promise<void> {
    this.working.set(key);
    try {
      await action();
      this.done.update((previous) => new Map([...previous, [key, done]]));
      this.error.set(null);
      this.registered.emit();
    } catch (error) {
      this.error.set(describeIpcError(toIpcError(error)));
    } finally {
      this.working.set(null);
    }
  }

  /** Each app's logo, from `public/agent-logos`. */
  private logoOf(client: Client): string {
    return `agent-logos/${client}.svg`;
  }
}
