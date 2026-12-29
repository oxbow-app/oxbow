import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { TabPanel, Tabs } from '@angular/aria/tabs';
import { TabBarComponent } from './tab-bar.component';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { WorkspaceTab } from '@tabs/models/workspace-tab';
import { PLATFORM } from '@shared/platform/platform.token';

const tabs: WorkspaceTab[] = [
  { kind: 'query', id: 'query:1', title: 'Query 1', queryId: '1' },
  {
    kind: 'table',
    id: 'table:public.orders',
    title: 'orders',
    table: { schema: 'public', table: 'orders' },
    tableKind: 'table',
  },
];

/** The tab bar as the window shell hosts it: inside `ngTabs`, next to one panel per tab. */
@Component({
  imports: [Tabs, TabPanel, TabBarComponent],
  template: `<div ngTabs>
    <app-tab-bar
      [tabs]="tabs"
      [activeId]="activeId()"
      (selected)="selected.push($event)"
      (closed)="closed.push($event)"
      (moved)="moved.push($event)"
      (created)="created = created + 1"
      (renamed)="renamed.push($event)"
    />
    @for (tab of tabs; track tab.id) {
      <section ngTabPanel [value]="tab.id"></section>
    }
  </div>`,
})
class TabBarHost {
  readonly tabs = tabs;
  readonly activeId = signal<string | null>('query:1');
  readonly selected: string[] = [];
  readonly closed: string[] = [];
  readonly moved: { id: string; to: number }[] = [];
  readonly renamed: { queryId: string; name: string }[] = [];
  created = 0;
}

describe('TabBarComponent', () => {
  let fixture: ComponentFixture<TabBarHost>;
  let host: HTMLElement;

  const nativeMenus = {
    popup: vi.fn<
      (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
    >(async () => undefined),
  };

  beforeEach(async () => {
    TestBed.configureTestingModule({
      providers: [{ provide: NativeMenuIpcService, useValue: nativeMenus }],
    });
    fixture = TestBed.createComponent(TabBarHost);
    await fixture.whenStable();
    await fixture.whenStable();
    host = fixture.nativeElement;
  });

  const selected = () => fixture.componentInstance.selected;
  const closed = () => fixture.componentInstance.closed;

  const tabElements = () => Array.from(host.querySelectorAll<HTMLElement>('[role="tab"]'));

  it('renders each tab with its title, the active one selected', () => {
    expect(tabElements().map((tab) => tab.textContent?.trim())).toEqual(['Query 1', 'orders']);
    expect(tabElements().map((tab) => tab.getAttribute('aria-selected'))).toEqual([
      'true',
      'false',
    ]);
    expect(host.querySelector('[role="tablist"]')?.getAttribute('aria-label')).toBe('Open tabs');
  });

  it('selects a tab on click', async () => {
    tabElements()[1].click();
    await fixture.whenStable();

    expect(selected()).toEqual(['table:public.orders']);
  });

  it('closes a tab from its close button without selecting it', () => {
    host.querySelector<HTMLButtonElement>('[aria-label="Close orders"]')?.click();

    expect(closed()).toEqual(['table:public.orders']);
    expect(selected()).toEqual([]);
  });

  it('closes a tab on middle click', () => {
    tabElements()[0].dispatchEvent(new MouseEvent('auxclick', { button: 1, bubbles: true }));

    expect(closed()).toEqual(['query:1']);
  });

  it('moves the focused tab with ⌃⇧→ and ⌃⇧←', () => {
    const press = (tab: HTMLElement, key: string) =>
      tab.dispatchEvent(
        new KeyboardEvent('keydown', {
          key,
          ctrlKey: true,
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );

    press(tabElements()[0], 'ArrowRight');
    press(tabElements()[1], 'ArrowLeft');

    expect(fixture.componentInstance.moved).toEqual([
      { id: 'query:1', to: 1 },
      { id: 'table:public.orders', to: 0 },
    ]);
    expect(selected()).toEqual([]);
  });

  it('asks for a new tab from the + button', () => {
    host.querySelector<HTMLButtonElement>('[aria-label="New Query Tab"]')?.click();

    expect(fixture.componentInstance.created).toBe(1);
  });

  it('links each tab to its panel', () => {
    const panel = host.querySelector('[role="tabpanel"]');

    expect(tabElements()[0].getAttribute('aria-controls')).toBe(panel?.id);
  });

  it('labels icon buttons with their shortcut', () => {
    expect(host.querySelector('[aria-label="New Query Tab"]')?.getAttribute('title')).toBe(
      'New Query Tab (⌘T)',
    );
  });

  describe('context menu', () => {
    const openMenu = (index: number) => {
      tabElements()[index].dispatchEvent(
        new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          clientX: 10,
          clientY: 20,
        }),
      );
    };
    const items = () => nativeMenus.popup.mock.lastCall![0];
    const labels = () => items().flatMap((item) => (item.kind === 'item' ? [item.text] : []));
    const choose = async (label: string) => {
      const item = items().find(
        (candidate) => candidate.kind === 'item' && candidate.text === label,
      );
      if (item?.kind === 'item') {
        item.choose();
      }
      await fixture.whenStable();
    };
    const field = () => host.querySelector<HTMLInputElement>('input[aria-label="Query name"]');
    const press = (key: string) => {
      field()?.dispatchEvent(
        new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }),
      );
    };

    it('shows the native menu at the pointer', () => {
      openMenu(0);
      expect(nativeMenus.popup.mock.lastCall![1]).toEqual({ x: 10, y: 20 });
    });

    it('offers Rename on a query tab and edits the title inline', async () => {
      openMenu(0);
      expect(labels()).toEqual(['Rename', 'Close Tab', 'Close Other Tabs']);

      await choose('Rename');
      expect(field()?.value).toBe('Query 1');

      field()!.value = '  Orders report ';
      press('Enter');
      expect(fixture.componentInstance.renamed).toEqual([
        { queryId: '1', name: '  Orders report ' },
      ]);
      await fixture.whenStable();
      expect(field()).toBeNull();
    });

    it('saves the new name when the field loses focus', async () => {
      openMenu(0);
      await choose('Rename');
      field()!.value = 'Blurred';
      field()!.dispatchEvent(new FocusEvent('blur'));

      expect(fixture.componentInstance.renamed).toEqual([{ queryId: '1', name: 'Blurred' }]);
    });

    it('cancels the rename with Esc', async () => {
      openMenu(0);
      await choose('Rename');
      field()!.value = 'Discarded';
      press('Escape');
      await fixture.whenStable();

      expect(fixture.componentInstance.renamed).toEqual([]);
      expect(field()).toBeNull();
      expect(tabElements()[0].textContent).toContain('Query 1');
    });

    it('starts the rename on double click of a query tab', async () => {
      tabElements()[0].dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
      await fixture.whenStable();

      expect(field()).not.toBeNull();
    });

    it('opens from Shift+F10 on a focused tab', () => {
      tabElements()[0].dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'F10',
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );

      expect(labels()).toContain('Rename');
    });

    it('gives a table tab no Rename and no inline rename', async () => {
      openMenu(1);
      expect(labels()).toEqual(['Close Tab', 'Close Other Tabs']);

      tabElements()[1].dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
      await fixture.whenStable();
      expect(field()).toBeNull();
    });

    it('closes the tab, or every other tab', async () => {
      openMenu(1);
      await choose('Close Tab');
      expect(closed()).toEqual(['table:public.orders']);

      openMenu(1);
      await choose('Close Other Tabs');
      expect(closed()).toEqual(['table:public.orders', 'query:1']);
    });
  });

  describe('window buttons', () => {
    const labels = () =>
      Array.from(host.querySelectorAll('.bar > button, .bar ox-window-controls button')).map(
        (button) => button.getAttribute('aria-label'),
      );

    it('has none on macOS, where the system draws the traffic lights', () => {
      expect(host.querySelector('ox-window-controls')).toBeNull();
    });

    it('ends the bar with minimize, maximize and close on Windows, after the robot and "+"', async () => {
      TestBed.resetTestingModule();
      TestBed.configureTestingModule({
        providers: [
          { provide: NativeMenuIpcService, useValue: nativeMenus },
          { provide: PLATFORM, useValue: 'windows' },
        ],
      });
      fixture = TestBed.createComponent(TabBarHost);
      await fixture.whenStable();
      host = fixture.nativeElement;
      expect(labels()).toEqual([
        'Agent Activity',
        'New Query Tab',
        'Minimize',
        'Maximize',
        'Close',
      ]);
      expect(host.querySelector('.new[aria-label="New Query Tab"]')?.getAttribute('title')).toBe(
        'New Query Tab (Ctrl+T)',
      );
    });
  });
});
