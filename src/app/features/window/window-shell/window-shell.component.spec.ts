import { Component } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { TabsService } from '@tabs/tabs.service';
import { WorkspaceTabContentDirective } from '@tabs/workspace-tab-content.directive';
import { WindowShellComponent } from './window-shell.component';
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

/** The shell as `App` uses it: a per-tab template and an empty state. */
@Component({
  imports: [WindowShellComponent, WorkspaceTabContentDirective],
  template: `<app-window-shell (newQuery)="newQueries = newQueries + 1">
    <ng-template shellTabContent let-tab
      ><p class="tab-body">{{ tab.title }} body</p></ng-template
    >
    <p shellEmpty class="empty">Nothing open</p>
  </app-window-shell>`,
})
class ShellHost {
  newQueries = 0;
}

describe('WindowShellComponent', () => {
  let fixture: ComponentFixture<ShellHost>;
  let tabs: TabsService;
  let host: HTMLElement;

  beforeEach(async () => {
    mockIPC((cmd) =>
      cmd === 'open_session' ? 'session-1' : cmd === 'session_time_zone' ? '+00:00' : null,
    );
    await TestBed.inject(SessionStateService).connect(local);
    tabs = TestBed.inject(TabsService);
    tabs.openQuery({ id: 'q1', name: 'Query 1' });
    fixture = TestBed.createComponent(ShellHost);
    await fixture.whenStable();
    host = fixture.nativeElement;
  });

  afterEach(() => clearMocks());

  const press = (key: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', {
      key,
      metaKey: true,
      bubbles: true,
      cancelable: true,
      ...init,
    });
    document.body.dispatchEvent(event);
    return event;
  };

  it('names the connection in the sidebar header only, and the time zone in the status bar', () => {
    expect(host.querySelector('.connection strong')?.textContent).toBe('Local');
    expect(host.querySelector('.connection small')?.textContent).toBe('MySQL');
    const status = host.querySelector('app-status-bar')?.textContent ?? '';
    expect(status).not.toContain('Local');
    expect(status).not.toContain('MySQL');
    expect(status).toContain('+00:00');
  });

  it('leaves the top of the sidebar and the tab bar as window drag regions', () => {
    expect(host.querySelector('.sidebar > .titlebar')?.hasAttribute('data-tauri-drag-region')).toBe(
      true,
    );
    expect(host.querySelector('app-tab-bar .bar')?.hasAttribute('data-tauri-drag-region')).toBe(
      true,
    );
  });

  it('asks for a new query with ⌘T and closes the active tab with ⌘W', async () => {
    const asked = press('t');
    expect(asked.defaultPrevented).toBe(true);
    expect(fixture.componentInstance.newQueries).toBe(1);

    tabs.openQuery({ id: 'q2', name: 'Query 2' });
    press('w');
    expect(tabs.tabs().map((tab) => tab.title)).toEqual(['Query 1']);

    await fixture.whenStable();
    expect(host.querySelectorAll('[role="tab"]')).toHaveLength(1);
  });

  it('switches tabs with ⌘1–9', () => {
    tabs.openQuery({ id: 'q2', name: 'Query 2' });
    tabs.openQuery({ id: 'q3', name: 'Query 3' });

    press('1');
    expect(tabs.active()?.title).toBe('Query 1');

    press('9');
    expect(tabs.active()?.title).toBe('Query 3');
  });

  it('leaves other keys alone', () => {
    const event = press('r');

    expect(event.defaultPrevented).toBe(false);
    expect(tabs.tabs()).toHaveLength(1);
  });

  it('focuses the sidebar search with ⌘F', () => {
    press('f');

    expect(document.activeElement).toBe(host.querySelector('ox-search-field input'));
  });

  it('asks before closing a tab with unsaved changes, and closes it on Discard', async () => {
    tabs.addCloseGuard(() => true);
    press('w');
    await fixture.whenStable();

    expect(host.querySelector('ox-confirm-sheet h2')?.textContent).toBe(
      'Discard changes to “Query 1”?',
    );
    expect(tabs.tabs()).toHaveLength(1);

    const discard = Array.from(
      host.querySelectorAll<HTMLButtonElement>('ox-confirm-sheet button'),
    ).find((button) => button.textContent?.trim() === 'Discard');
    discard?.click();
    await fixture.whenStable();

    expect(tabs.tabs()).toEqual([]);
    expect(host.querySelector('ox-confirm-sheet')).toBeNull();
  });

  it('shows the toolbar row only while a tab is open', async () => {
    expect(host.querySelector('.toolbar')).not.toBeNull();

    tabs.closeActive();
    await fixture.whenStable();

    expect(host.querySelector('.toolbar')).toBeNull();
  });

  it('renders each tab in its own panel and keeps it alive when switching', async () => {
    tabs.openQuery({ id: 'q2', name: 'Query 2' });
    await fixture.whenStable();
    tabs.selectPosition(1);
    await fixture.whenStable();

    const panels = Array.from(host.querySelectorAll<HTMLElement>('[role="tabpanel"]'));
    expect(panels).toHaveLength(2);
    expect(panels.map((panel) => panel.hasAttribute('inert'))).toEqual([false, true]);
    expect(panels.map((panel) => panel.textContent?.trim())).toEqual([
      'Query 1 body',
      'Query 2 body',
    ]);
  });

  it('shows the empty state when every tab is closed', async () => {
    tabs.closeActive();
    await fixture.whenStable();

    expect(host.querySelector('[role="tabpanel"]')).toBeNull();
    expect(host.querySelector('.empty')?.textContent).toBe('Nothing open');
  });

  it('asks for a new query from the tab bar button', async () => {
    host.querySelector<HTMLButtonElement>('[aria-label="New Query Tab"]')?.click();

    expect(fixture.componentInstance.newQueries).toBe(1);
  });

  it('disconnects from the header button', async () => {
    host.querySelector<HTMLButtonElement>('[aria-label="Disconnect"]')?.click();
    await fixture.whenStable();

    expect(TestBed.inject(SessionStateService).connected()).toBe(false);
  });

  describe('connection menu', () => {
    const remote: ConnectionConfig = { ...local, id: 'c2', name: 'Remote' };
    let shown: readonly NativeMenuItem[];

    beforeEach(() => {
      shown = [];
      vi.spyOn(TestBed.inject(NativeMenuIpcService), 'popup').mockImplementation(async (items) => {
        shown = items;
      });
      vi.spyOn(TestBed.inject(ConnectionsStoreService).connections, 'hasValue').mockReturnValue(
        true,
      );
      vi.spyOn(TestBed.inject(ConnectionsStoreService).connections, 'value').mockReturnValue([
        local,
        remote,
      ]);
    });

    const open = async () => {
      host.querySelector<HTMLButtonElement>('.connection .identity')?.click();
      await fixture.whenStable();
    };
    const texts = () => shown.map((item) => (item.kind === 'item' ? item.text : item.kind));

    it('lists the saved connections from the name, with a chevron', async () => {
      await open();

      expect(texts()).toEqual([
        '✓ Local',
        'Remote',
        'separator',
        'Back Up…',
        'Restore…',
        'separator',
        'Search Data…',
        'Processes',
        'Users',
        'separator',
        'Manage Connections…',
        'Disconnect',
      ]);
      expect(host.querySelector('.connection .identity .chevron')).not.toBeNull();
    });

    it('opens the same menu on a right-click of the name, instead of the webview menu', async () => {
      const click = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      host.querySelector<HTMLButtonElement>('.connection .identity')?.dispatchEvent(click);
      await fixture.whenStable();

      expect(click.defaultPrevented).toBe(true);
      expect(texts()).toContain('Search Data…');
    });

    it('opens the Processes and Users tabs', async () => {
      await open();
      const processes = shown.find((item) => item.kind === 'item' && item.text === 'Processes');
      if (processes?.kind === 'item') processes.choose();

      expect(TestBed.inject(TabsService).active()).toEqual({
        kind: 'server',
        id: 'server-processes',
        title: 'Processes',
        page: 'processes',
      });
    });

    it('switches to the chosen connection', async () => {
      await open();
      const remoteItem = shown[1];
      if (remoteItem.kind === 'item') remoteItem.choose();

      await vi.waitFor(() =>
        expect(TestBed.inject(SessionStateService).connection()?.id).toBe('c2'),
      );
    });

    it('shows the error and stays connected when the switch fails', async () => {
      mockIPC((cmd) => {
        if (cmd === 'open_session') {
          throw { kind: 'connection', message: 'refused' };
        }
        return null;
      });
      await open();
      const remoteItem = shown[1];
      if (remoteItem.kind === 'item') remoteItem.choose();
      await vi.waitFor(() => {
        fixture.detectChanges();
        expect(host.querySelector('ox-error-message')).not.toBeNull();
      });

      expect(TestBed.inject(SessionStateService).connection()?.id).toBe('c1');
    });

    it('offers Trust and Connect when the SSH server is unknown, then switches', async () => {
      let trusted = false;
      mockIPC((cmd) => {
        if (cmd === 'open_session') {
          if (!trusted) {
            throw {
              kind: 'sshUnknownHostKey',
              host: 'bastion.example.com',
              port: 22,
              algorithm: 'ssh-ed25519',
              fingerprint: 'SHA256:abc',
              publicKey: 'ssh-ed25519 AAAA',
            };
          }
          return 'session-2';
        }
        if (cmd === 'trust_ssh_host_key') {
          trusted = true;
        }
        return null;
      });
      await open();
      const remoteItem = shown[1];
      if (remoteItem.kind === 'item') remoteItem.choose();
      await vi.waitFor(() => {
        fixture.detectChanges();
        expect(host.querySelector('app-host-key-prompt')).not.toBeNull();
      });
      expect(host.querySelector('.switch-error')).toBeNull();
      expect(TestBed.inject(SessionStateService).connection()?.id).toBe('c1');

      host.querySelector<HTMLButtonElement>('app-host-key-prompt .trust')?.click();

      await vi.waitFor(() =>
        expect(TestBed.inject(SessionStateService).connection()?.id).toBe('c2'),
      );
    });

    it('Manage Connections… and Disconnect leave the workspace', async () => {
      await open();
      const manage = shown.find(
        (item) => item.kind === 'item' && item.text === 'Manage Connections…',
      );
      if (manage?.kind === 'item') manage.choose();

      await vi.waitFor(() => expect(TestBed.inject(SessionStateService).connected()).toBe(false));
    });
  });
});
