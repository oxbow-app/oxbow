import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';

describe('NativeMenuIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let nextRid: number;

  beforeEach(() => {
    calls = [];
    nextRid = 1;
    (globalThis as { isTauri?: boolean }).isTauri = true;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'plugin:menu|new' ? [nextRid++, `id-${nextRid}`] : null;
    });
  });

  afterEach(() => {
    clearMocks();
    delete (globalThis as { isTauri?: boolean }).isTauri;
  });

  const closed = (): unknown[] =>
    calls
      .filter((call) => call.cmd === 'plugin:resources|close')
      .map((call) => (call.args as { rid: number }).rid);

  it('closes the menu shown before, and its items, when the next one opens', async () => {
    const menus = TestBed.inject(NativeMenuIpcService);
    const items = [
      { kind: 'item' as const, text: 'Open', choose: () => undefined },
      { kind: 'separator' as const },
    ];

    await menus.popup(items);
    // Still open: the chosen item's action may arrive after popup() returns.
    expect(closed()).toEqual([]);

    await menus.popup(items);
    await Promise.resolve();

    // The first popup made the two items (rids 1 and 2), then the menu (3).
    expect(closed().sort()).toEqual([1, 2, 3]);
  });

  it('closes both menus of two quick clicks when the next one opens', async () => {
    const menus = TestBed.inject(NativeMenuIpcService);
    const items = [{ kind: 'item' as const, text: 'Open', choose: () => undefined }];

    await Promise.all([menus.popup(items), menus.popup(items)]);
    await menus.popup(items);
    await Promise.resolve();

    // The two first popups made an item and a menu each (rids 1 to 4).
    expect(closed().sort()).toEqual([1, 2, 3, 4]);
  });

  it('builds a submenu with its items and closes them all with the menu', async () => {
    const menus = TestBed.inject(NativeMenuIpcService);
    const items = [
      {
        kind: 'submenu' as const,
        text: 'Move to Folder',
        items: [{ kind: 'item' as const, text: 'Work', choose: () => undefined }],
      },
    ];

    await menus.popup(items);
    const kinds = calls
      .filter((call) => call.cmd === 'plugin:menu|new')
      .map((call) => (call.args as { kind: string }).kind);
    expect(kinds).toEqual(['MenuItem', 'Submenu', 'Menu']);

    await menus.popup([{ kind: 'separator' }]);
    await Promise.resolve();

    // The item (rid 1), its submenu (2) and the menu (3).
    expect(closed().sort()).toEqual([1, 2, 3]);
  });

  it('settles without a menu when the backend cannot build it', async () => {
    mockIPC(() => Promise.reject(new Error('no menu')));
    const menus = TestBed.inject(NativeMenuIpcService);

    await expect(
      menus.popup([{ kind: 'item', text: 'Open', choose: () => undefined }]),
    ).resolves.toBeUndefined();
  });
});
