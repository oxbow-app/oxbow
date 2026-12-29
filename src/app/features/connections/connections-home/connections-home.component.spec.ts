import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionsHomeComponent } from '@connections/connections-home/connections-home.component';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionGroup } from '@connections/ipc/connection-group';
import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { CONNECTION_OPENER } from '@connections/connection-opener.token';
import { StartupFailure } from '@connections/models/startup-failure';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';

const connection = (
  id: string,
  name: string,
  extra: Partial<ConnectionConfig> = {},
): ConnectionConfig => ({
  id,
  name,
  engine: 'postgres',
  host: 'localhost',
  port: 54329,
  user: 'oxbow',
  database: 'oxbow',
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
  ...extra,
});

describe('ConnectionsHomeComponent', () => {
  let fixture: ComponentFixture<ConnectionsHomeComponent>;
  let host: HTMLElement;
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let saved: ConnectionConfig[];
  let reply: (cmd: string, args: InvokeArgs | undefined) => unknown;
  /** The connections the screen opened, in order. */
  let opened: string[];
  /** What opening a connection rejects with; null when it opens. */
  let openFailure: unknown;
  /** The reason the connection of last time could not be reopened at startup. */
  let startupFailure: StartupFailure | null;

  beforeEach(() => {
    opened = [];
    openFailure = null;
    startupFailure = null;
    TestBed.configureTestingModule({
      providers: [
        {
          provide: CONNECTION_OPENER,
          useValue: {
            connectingId: signal(null),
            connect: async (config: ConnectionConfig) => {
              if (openFailure !== null) {
                throw openFailure;
              }
              opened.push(config.id);
            },
            takeStartupFailure: () => startupFailure,
          },
        },
      ],
    });
    calls = [];
    saved = [
      connection('c1', 'Local'),
      connection('c2', 'Staging', { engine: 'mySql', port: 3306, database: null }),
    ];
    reply = (cmd, args) => {
      switch (cmd) {
        case 'list_connections':
          return saved;
        case 'delete_connection':
          saved = saved.filter((item) => item.id !== (args as { id: string }).id);
          return null;
        case 'duplicate_connection': {
          const { id, copyId, name } = args as { id: string; copyId: string; name: string };
          const copy = { ...saved.find((item) => item.id === id)!, id: copyId, name };
          saved = [...saved, copy];
          return copy;
        }
        default:
          return null;
      }
    };
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return reply(cmd, args);
    });
  });

  afterEach(() => clearMocks());

  async function render(): Promise<void> {
    fixture = TestBed.createComponent(ConnectionsHomeComponent);
    host = fixture.nativeElement;
    await settle();
  }

  const settle = async () => {
    for (let round = 0; round < 3; round++) {
      await fixture.whenStable();
      await new Promise((resolve) => setTimeout(resolve));
    }
  };
  const rows = () => Array.from(host.querySelectorAll<HTMLElement>('[role="treeitem"]'));
  const button = (label: string) =>
    Array.from(host.querySelectorAll<HTMLButtonElement>('button')).find(
      (b) => b.textContent?.trim() === label || b.getAttribute('aria-label') === label,
    )!;

  it('lists the saved connections with engine, host and database, the first one selected', async () => {
    await render();

    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
      'Local',
      'Staging',
    ]);
    expect(rows()[0].querySelector('.details')?.textContent?.replace(/\s+/g, ' ').trim()).toBe(
      'PostgreSQL · localhost:54329 / oxbow',
    );
    expect(rows()[1].textContent).toContain('MySQL · localhost:3306');
    expect(rows()[0].getAttribute('aria-selected')).toBe('true');
  });

  it('shows the new connection form beside an empty list when nothing is saved', async () => {
    saved = [];
    await render();

    expect(host.textContent).toContain('No Saved Connections');
    expect(host.querySelector('app-connection-form h2')?.textContent).toBe('New Connection');
  });

  it('shows the form of the selected connection and switches it with the selection', async () => {
    await render();

    expect(host.querySelector('app-connection-form h2')?.textContent).toBe('Edit Connection');
    expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('Local');

    rows()[1].click();
    await settle();

    expect(rows()[1].getAttribute('aria-selected')).toBe('true');
    expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('Staging');
    expect(host.querySelector<HTMLInputElement>('input[aria-label="Port"]')?.value).toBe('3306');
  });

  describe('with unsaved edits in the form', () => {
    const name = () => host.querySelector<HTMLInputElement>('#connection-name')!;
    async function typeName(value: string): Promise<void> {
      name().value = value;
      name().dispatchEvent(new Event('input'));
      await settle();
    }
    const details = (index: number) => rows()[index].querySelector('.details')?.textContent?.trim();

    it('keeps the edits when switching away, marks the row, and resumes them on return', async () => {
      await render();
      await typeName('Local (edited)');

      rows()[1].click();
      await settle();

      expect(host.querySelector('ox-confirm-sheet')).toBeNull();
      expect(name().value).toBe('Staging');
      expect(details(0)).toBe('Edited · not saved');

      rows()[0].click();
      await settle();
      expect(name().value).toBe('Local (edited)');
    });

    it('keeps a half-filled new connection in the list to resume later', async () => {
      await render();
      button('New Connection').click();
      await settle();
      await typeName('Analytics');

      rows()[1].click();
      await settle();

      expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
        'New Connection',
        'Local',
        'Staging',
      ]);
      expect(details(0)).toBe('Not saved yet · Edited');

      rows()[0].click();
      await settle();
      expect(name().value).toBe('Analytics');
    });

    it('drops the half-filled new connection with −', async () => {
      await render();
      button('New Connection').click();
      await settle();
      await typeName('Analytics');

      button('Discard New Connection').click();
      await settle();

      expect(host.querySelector('ox-confirm-sheet')).toBeNull();
      expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
        'Local',
        'Staging',
      ]);
    });

    it('forgets the draft once the connection goes back to its saved values', async () => {
      await render();
      await typeName('Local (edited)');
      await typeName('Local');

      expect(details(0)).not.toContain('Edited');
    });
  });

  it('switches without asking when the form has no edits', async () => {
    await render();

    rows()[1].click();
    await settle();

    expect(host.querySelector('ox-confirm-sheet')).toBeNull();
    expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('Staging');
  });

  it('starts an empty form with + and lists an unsaved New Connection entry', async () => {
    await render();

    button('New Connection').click();
    await settle();

    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
      'New Connection',
      'Local',
      'Staging',
    ]);
    expect(rows()[0].getAttribute('aria-selected')).toBe('true');
    expect(host.querySelector('app-connection-form h2')?.textContent).toBe('New Connection');
    expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('');
    // "−" drops the unsaved entry (see the drafts tests).
    expect(button('Discard New Connection').disabled).toBe(false);
  });

  describe('moving a connection', () => {
    const names = () => rows().map((row) => row.querySelector('.name')?.textContent);
    const moveDown = () =>
      rows()[0].dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'ArrowDown',
          ctrlKey: true,
          shiftKey: true,
          bubbles: true,
        }),
      );

    it('saves the new order with ⌃⇧↓, keeping the selection and the form', async () => {
      await render();
      const form = host.querySelector<HTMLInputElement>('#connection-name')!;
      form.value = 'Local edited';
      form.dispatchEvent(new Event('input'));
      await settle();

      moveDown();
      await settle();

      expect(names()).toEqual(['Staging', 'Local']);
      expect(calls.find((call) => call.cmd === 'save_connection_layout')?.args).toEqual({
        layout: {
          order: [
            { kind: 'connection', id: 'c2' },
            { kind: 'connection', id: 'c1' },
          ],
          groups: [],
        },
      });
      expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('Local edited');
      expect(calls.filter((call) => call.cmd === 'list_connections')).toHaveLength(1);
    });

    it('does nothing past the end of the list', async () => {
      await render();
      rows()[1].dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'ArrowDown',
          ctrlKey: true,
          shiftKey: true,
          bubbles: true,
        }),
      );
      await settle();

      expect(names()).toEqual(['Local', 'Staging']);
      expect(calls.some((call) => call.cmd === 'save_connection_layout')).toBe(false);
    });

    it('goes back to the saved order and says why when saving fails', async () => {
      await render();
      const original = reply;
      reply = (cmd, args) => {
        if (cmd === 'save_connection_layout') {
          throw { kind: 'connectionStore', message: 'disk full' };
        }
        return original(cmd, args);
      };

      moveDown();
      await settle();

      expect(names()).toEqual(['Local', 'Staging']);
      expect(host.querySelector('.problem, ox-error-message')).not.toBeNull();
    });
  });

  it('explains a failed load and retries', async () => {
    reply = () => Promise.reject({ kind: 'corrupt' });
    await render();

    expect(host.textContent).toContain('Oxbow can’t read its saved connections.');

    reply = () => saved;
    button('Try Again').click();
    await settle();

    expect(rows()).toHaveLength(2);
  });

  it('drops the unsaved entry when another connection is chosen', async () => {
    await render();
    button('New Connection').click();
    await settle();

    rows()[2].click();
    await settle();

    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
      'Local',
      'Staging',
    ]);
    expect(rows()[1].getAttribute('aria-selected')).toBe('true');
    expect(host.querySelector<HTMLInputElement>('#connection-name')?.value).toBe('Staging');
  });

  it('opens the selected connection, saving the form first', async () => {
    await render();

    button('Connect').click();
    await settle();

    expect(opened).toEqual(['c1']);
    expect(calls.some((call) => call.cmd === 'save_connection')).toBe(true);
  });

  it('connects on double click', async () => {
    await render();

    rows()[1].dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await settle();

    expect(opened).toEqual(['c2']);
  });

  it('selects the connection of last time with the reason it could not be reopened at startup', async () => {
    startupFailure = {
      connection: saved[1],
      error: toIpcError({ kind: 'authenticationFailed', message: 'denied' }),
    };
    await render();

    expect(rows()[1].getAttribute('aria-selected')).toBe('true');
    expect(host.querySelector('ox-error-message')).not.toBeNull();
    expect(opened).toEqual([]);
  });

  it('shows why connecting failed', async () => {
    openFailure = { kind: 'authenticationFailed', message: 'denied' };
    await render();

    button('Connect').click();
    await settle();

    expect(host.querySelector('ox-error-message')?.textContent).toContain(
      'The server rejected the user name or password.',
    );
    expect(opened).toEqual([]);
  });

  it('adds a connection and reloads the list with it selected', async () => {
    await render();
    button('New Connection').click();
    await settle();

    const type = (selector: string, value: string) => {
      const input = host.querySelector<HTMLInputElement>(selector)!;
      input.value = value;
      input.dispatchEvent(new Event('input'));
    };
    type('#connection-name', 'Analytics');
    type('#connection-user', 'analyst');
    reply = (cmd, args) => {
      if (cmd === 'save_connection') {
        saved = [...saved, (args as { config: ConnectionConfig }).config];
        return null;
      }
      return saved;
    };
    button('Save').click();
    await settle();

    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual([
      'Local',
      'Staging',
      'Analytics',
    ]);
    expect(rows()[2].getAttribute('aria-selected')).toBe('true');
    expect(host.querySelector('app-connection-form h2')?.textContent).toBe('Edit Connection');
  });

  it('asks before deleting, in a sheet, and deletes on confirm', async () => {
    await render();

    button('Delete Connection…').click();
    await settle();

    const sheet = host.querySelector('ox-confirm-sheet');
    expect(sheet?.querySelector('h2')?.textContent).toBe('Delete “Local”?');
    expect(calls.some((call) => call.cmd === 'delete_connection')).toBe(false);

    button('Delete').click();
    await settle();

    expect(calls.find((call) => call.cmd === 'delete_connection')?.args).toEqual({ id: 'c1' });
    expect(host.querySelector('ox-confirm-sheet')).toBeNull();
    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual(['Staging']);
  });

  it('keeps the list on screen while it reloads after a delete, instead of flashing a loading state', async () => {
    await render();
    let finishList: (list: ConnectionConfig[]) => void = () => undefined;
    const original = reply;
    reply = (cmd, args) =>
      cmd === 'list_connections'
        ? new Promise((resolve) => (finishList = resolve))
        : original(cmd, args);

    button('Delete Connection…').click();
    await settle();
    button('Delete').click();
    // Not `settle`: it waits for the reload, which this test holds back.
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector('ox-confirm-sheet')).toBeNull();
    });

    expect(host.textContent).not.toContain('Loading Connections');
    expect(rows().length).toBeGreaterThan(0);
    finishList(saved);
    await settle();
    expect(rows().map((row) => row.querySelector('.name')?.textContent)).toEqual(['Staging']);
  });

  it('selects a connection on right-click instead of showing the webview menu', async () => {
    await render();

    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    rows()[1].dispatchEvent(event);
    await settle();

    expect(event.defaultPrevented).toBe(true);
    expect(rows()[1].getAttribute('aria-selected')).toBe('true');
  });

  it('duplicates a connection from its menu and selects the copy', async () => {
    const menus: NativeMenuItem[][] = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: NativeMenuIpcService,
          useValue: { popup: async (items: NativeMenuItem[]) => void menus.push(items) },
        },
      ],
    });
    await render();

    rows()[1].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await settle();
    const duplicate = menus
      .at(-1)!
      .find((item) => item.kind === 'item' && item.text === 'Duplicate');
    if (duplicate?.kind === 'item') {
      duplicate.choose();
    }
    await settle();

    const call = calls.find((candidate) => candidate.cmd === 'duplicate_connection');
    expect(call?.args).toMatchObject({ id: 'c2', name: 'Staging copy' });
    expect(rows().map((row) => row.getAttribute('aria-selected'))).toEqual([
      'false',
      'false',
      'true',
    ]);
    expect(rows()[2].textContent).toContain('Staging copy');
  });

  it('keeps the connection when the delete is cancelled', async () => {
    await render();

    button('Delete Connection…').click();
    await settle();
    button('Cancel').click();
    await settle();

    expect(host.querySelector('ox-confirm-sheet')).toBeNull();
    expect(calls.some((call) => call.cmd === 'delete_connection')).toBe(false);
    expect(rows()).toHaveLength(2);
  });

  it('shows why a delete failed and keeps the sheet open', async () => {
    await render();
    reply = (cmd) =>
      cmd === 'delete_connection'
        ? Promise.reject({ kind: 'backend', operation: 'delete' })
        : saved;

    button('Delete Connection…').click();
    await settle();
    button('Delete').click();
    await settle();

    expect(host.querySelector('ox-confirm-sheet')?.textContent).toContain(
      'The Keychain couldn’t complete the request.',
    );
  });

  describe('search and groups', () => {
    let groups: ConnectionGroup[];
    let order: LayoutEntry[];
    let menus: NativeMenuItem[][];

    beforeEach(() => {
      groups = [{ id: 'g', name: 'Work', collapsed: false, connectionIds: ['c2'] }];
      order = [];
      menus = [];
      const base = reply;
      reply = (cmd, args) => {
        if (cmd === 'connection_layout') {
          return { order, groups };
        }
        if (cmd === 'save_connection_layout') {
          ({ order, groups } = (args as { layout: ConnectionLayout }).layout);
          return null;
        }
        return base(cmd, args);
      };
      TestBed.configureTestingModule({
        providers: [
          {
            provide: NativeMenuIpcService,
            useValue: { popup: async (items: NativeMenuItem[]) => void menus.push(items) },
          },
        ],
      });
    });

    const names = () => rows().map((row) => row.querySelector('.name, .group-name')?.textContent);
    const search = async (text: string) => {
      const field = host.querySelector<HTMLInputElement>('ox-search-field input')!;
      field.value = text;
      field.dispatchEvent(new Event('input'));
      await settle();
    };
    const choose = (items: readonly NativeMenuItem[], text: string) => {
      const item = items.find(
        (candidate) =>
          (candidate.kind === 'item' || candidate.kind === 'submenu') && candidate.text === text,
      );
      if (item?.kind === 'item') {
        item.choose();
      }
      return item;
    };

    it('lists an older file’s ungrouped connections, then each group as a folder', async () => {
      await render();

      expect(names()).toEqual(['Local', 'Work', 'Staging']);
      const folder = host.querySelector('[data-group-id="g"]')!;
      expect(folder.getAttribute('aria-expanded')).toBe('true');
      expect(folder.querySelector('.count')?.textContent).toBe('1');
    });

    it('filters by engine ignoring case, and says when nothing matches', async () => {
      await render();

      await search('MYSQL');
      expect(names()).toEqual(['Work', 'Staging']);

      await search('nowhere');
      expect(rows()).toHaveLength(0);
      expect(host.textContent).toContain('No connections match ‘nowhere’');
    });

    it('keeps connections and groups in the saved order, interleaved', async () => {
      saved = [...saved, connection('c3', 'Notes')];
      order = [
        { kind: 'connection', id: 'c3' },
        { kind: 'group', id: 'g' },
        { kind: 'connection', id: 'c1' },
      ];
      await render();

      expect(names()).toEqual(['Notes', 'Work', 'Staging', 'Local']);
    });

    it('moves a group below a connection with ⌃⇧↓, and from its menu', async () => {
      saved = [...saved, connection('c3', 'Notes')];
      await render();
      const header = () => host.querySelector<HTMLElement>('[data-group-id="g"]')!;

      header().dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'ArrowUp',
          ctrlKey: true,
          shiftKey: true,
          bubbles: true,
        }),
      );
      await settle();
      expect(names()).toEqual(['Local', 'Work', 'Staging', 'Notes']);

      header()
        .querySelector('.group-row')!
        .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await settle();
      expect(
        menus.at(-1)!.find((item) => item.kind === 'item' && item.text === 'Move Down'),
      ).toMatchObject({
        enabled: true,
      });
      choose(menus.at(-1)!, 'Move Down');
      await settle();
      expect(names()).toEqual(['Local', 'Notes', 'Work', 'Staging']);
      expect(order).toEqual([
        { kind: 'connection', id: 'c1' },
        { kind: 'connection', id: 'c3' },
        { kind: 'group', id: 'g' },
      ]);
    });

    it('moves a connection to another group from its menu, and back out of it', async () => {
      groups = [...groups, { id: 'h', name: 'Home', collapsed: false, connectionIds: [] }];
      await render();

      rows()[0].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await settle();
      const submenu = choose(menus.at(-1)!, 'Move to Folder');
      expect(submenu?.kind).toBe('submenu');
      if (submenu?.kind === 'submenu') {
        choose(submenu.items, 'Home');
      }
      await settle();
      expect(groups.find((group) => group.id === 'h')?.connectionIds).toEqual(['c1']);

      const local = host.querySelector<HTMLElement>('[data-connection-id="c1"]')!;
      local.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await settle();
      choose(menus.at(-1)!, 'Remove from Folder');
      await settle();
      expect(groups.find((group) => group.id === 'h')?.connectionIds).toEqual([]);
      // It comes out right after the group it left.
      expect(names()).toEqual(['Work', 'Staging', 'Home', 'Local']);
    });

    it('creates a folder from New Folder…, named in a sheet', async () => {
      await render();

      button('New Folder…').click();
      await settle();
      const field = host.querySelector<HTMLInputElement>('app-group-name-sheet input')!;
      field.value = 'Clients';
      field.dispatchEvent(new Event('input'));
      button('Create').click();
      await settle();

      expect(groups.map((group) => group.name)).toEqual(['Work', 'Clients']);
      expect(host.querySelector('app-group-name-sheet')).toBeNull();
    });

    it('refuses a group name another group has', async () => {
      await render();

      button('New Folder…').click();
      await settle();
      const field = host.querySelector<HTMLInputElement>('app-group-name-sheet input')!;
      field.value = 'work';
      field.dispatchEvent(new Event('input'));
      button('Create').click();
      await settle();

      expect(host.querySelector('app-group-name-sheet')?.textContent).toContain(
        'Another folder has this name.',
      );
      expect(groups).toHaveLength(1);
    });

    it('asks before deleting a group with connections, and keeps them', async () => {
      await render();

      host
        .querySelector('[data-group-id="g"] .group-row')!
        .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await settle();
      choose(menus.at(-1)!, 'Delete Folder…');
      await settle();
      button('Delete Folder').click();
      await settle();

      expect(groups).toEqual([]);
      expect(names()).toEqual(['Local', 'Staging']);
      expect(order).toEqual([
        { kind: 'connection', id: 'c1' },
        { kind: 'connection', id: 'c2' },
      ]);
      expect(calls.some((call) => call.cmd === 'delete_connection')).toBe(false);
    });

    it('remembers a folded group', async () => {
      await render();

      host.querySelector<HTMLElement>('[data-group-id="g"]')!.click();
      await settle();

      expect(groups[0].collapsed).toBe(true);
      expect(names()).toEqual(['Local', 'Work']);
    });
  });
});
