import { Service, inject } from '@angular/core';
import type { MenuItem, PredefinedMenuItem, Submenu } from '@tauri-apps/api/menu';
import { PAGE_ZOOM } from '@core/ipc/app/page-zoom.token';
import { isDesktopApp } from '@core/ipc/is-desktop-app';

/** A standard macOS edit command, handled by the focused text field through the responder chain. */
export type EditCommand = 'Undo' | 'Redo' | 'Cut' | 'Copy' | 'Paste' | 'SelectAll';

/**
 * An item of a native context menu: an action of ours, a standard edit command, a separator line, or a submenu
 * ("Move to Folder ▸") holding more items.
 */
export type NativeMenuItem =
  | { kind: 'item'; text: string; enabled?: boolean; choose: () => void }
  | { kind: 'edit'; command: EditCommand }
  | { kind: 'separator' }
  | { kind: 'submenu'; text: string; enabled?: boolean; items: readonly NativeMenuItem[] };

/** The menu classes of `@tauri-apps/api/menu`, loaded when the first menu opens. */
type MenuApi = typeof import('@tauri-apps/api/menu');
/** A built item of a menu or submenu. */
type BuiltItem = MenuItem | PredefinedMenuItem | Submenu;

/** Something the backend keeps alive until it is closed: a menu or one of its items. */
type MenuResource = { close(): Promise<void> };

/**
 * Native macOS context menus (Tauri's menu API), shown in place of the webview's own (Reload, Inspect Element,
 * or WebKit's long text-field menu). Each item of ours runs its `choose` when picked. Outside the Tauri window
 * there is none.
 *
 * A menu and its items live in the backend until closed. They are closed when the next menu opens, not when
 * `popup()` returns: on macOS it returns as the menu goes away, and the chosen item's action reaches the
 * webview after that, through the item's own channel, which closing would drop.
 */
@Service()
export class NativeMenuIpcService {
  private readonly zoom = inject(PAGE_ZOOM);
  /** The menu last shown and its items, closed when the next one opens. */
  private shown: MenuResource[] = [];

  /**
   * Shows `items` at `at` (window coordinates, as a mouse event's `clientX`/`clientY`), or at the pointer. A menu
   * that cannot be built or shown leaves the click without one; callers do not wait for it.
   */
  async popup(items: readonly NativeMenuItem[], at?: { x: number; y: number }): Promise<void> {
    if (!isDesktopApp()) {
      return;
    }
    try {
      const [api, { LogicalPosition }] = await Promise.all([
        import('@tauri-apps/api/menu'),
        import('@tauri-apps/api/dpi'),
      ]);
      this.release();
      const built = await this.build(api, items);
      // Added to what the next menu closes, not in place of it: another menu may have opened while these
      // were built, and it must be closed too.
      this.shown = [...this.shown, ...built];
      const menu = await api.Menu.new({ items: built });
      this.shown = [...this.shown, menu];
      // The page's pixels are the window's divided by the zoom.
      const scale = this.zoom();
      await menu.popup(
        at === undefined ? undefined : new LogicalPosition(at.x * scale, at.y * scale),
      );
    } catch {
      return;
    }
  }

  /**
   * Builds `items`, and the items of their submenus first. A submenu's items are added to what the next menu
   * closes here; the caller adds the ones it gets back.
   */
  private async build(api: MenuApi, items: readonly NativeMenuItem[]): Promise<BuiltItem[]> {
    return Promise.all(
      items.map(async (item): Promise<BuiltItem> => {
        switch (item.kind) {
          case 'separator':
            return api.PredefinedMenuItem.new({ item: 'Separator' });
          case 'edit':
            return api.PredefinedMenuItem.new({ item: item.command });
          case 'item':
            return api.MenuItem.new({
              text: item.text,
              enabled: item.enabled ?? true,
              action: () => item.choose(),
            });
          case 'submenu': {
            const children = await this.build(api, item.items);
            this.shown = [...this.shown, ...children];
            return api.Submenu.new({
              text: item.text,
              enabled: item.enabled ?? true,
              items: children,
            });
          }
        }
      }),
    );
  }

  /** Closes the menu shown before; a failure only leaves it alive, as every menu was before. */
  private release(): void {
    const shown = this.shown;
    this.shown = [];
    for (const resource of shown) {
      void resource.close().catch(() => undefined);
    }
  }
}
