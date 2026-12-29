import { TestBed } from '@angular/core/testing';
import { TabsService } from './tabs.service';

describe('TabsService', () => {
  let tabs: TabsService;

  let count: number;
  /** Opens the tab of a new saved query named "Query N". */
  const open = () => tabs.openQuery({ id: `q${++count}`, name: `Query ${count}` });

  beforeEach(() => {
    count = 0;
    tabs = TestBed.inject(TabsService);
  });

  const titles = () => tabs.tabs().map((tab) => tab.title);

  it('starts empty', () => {
    expect(tabs.tabs()).toEqual([]);
    expect(tabs.active()).toBeNull();
  });

  it('opens a tab per saved query and selects each one', () => {
    open();
    const second = open();

    expect(titles()).toEqual(['Query 1', 'Query 2']);
    expect(tabs.active()).toEqual(second);
    expect(second).toEqual({ kind: 'query', id: 'query:q2', title: 'Query 2', queryId: 'q2' });
  });

  it('keeps one Agent Activity tab and selects it when opened again', () => {
    const agent = tabs.openAgent();
    open();

    tabs.openAgent();

    expect(titles()).toEqual(['Agent Activity', 'Query 1']);
    expect(tabs.active()).toEqual(agent);
  });

  it('moves a tab without changing the active one', () => {
    const first = open();
    open();
    tabs.select(first.id);

    tabs.move(first.id, 1);

    expect(titles()).toEqual(['Query 2', 'Query 1']);
    expect(tabs.activeId()).toBe(first.id);
  });

  it('opens a new tab right after the active one', () => {
    const first = open();
    open();
    tabs.select(first.id);

    open();

    expect(titles()).toEqual(['Query 1', 'Query 3', 'Query 2']);
  });

  it('focuses the open tab when a table is opened twice', () => {
    const orders = { schema: 'public', table: 'orders' };
    tabs.openTable(orders);
    open();

    const again = tabs.openTable(orders);

    expect(tabs.tabs()).toHaveLength(2);
    expect(tabs.activeId()).toBe(again.id);
    expect(again).toEqual({
      kind: 'table',
      id: 'table:public.orders',
      title: 'orders',
      table: orders,
      tableKind: 'table',
    });
  });

  it('selects the tab to the right when the active tab closes', () => {
    const first = open();
    const second = open();
    open();
    tabs.select(second.id);

    tabs.close(second.id);

    expect(titles()).toEqual(['Query 1', 'Query 3']);
    expect(tabs.active()?.title).toBe('Query 3');
    expect(first.id).not.toBe(tabs.activeId());
  });

  it('selects the tab to the left when the last tab closes', () => {
    open();
    const last = open();

    tabs.close(last.id);

    expect(tabs.active()?.title).toBe('Query 1');
  });

  it('keeps the selection when an inactive tab closes', () => {
    const first = open();
    const second = open();

    tabs.close(first.id);

    expect(tabs.activeId()).toBe(second.id);
  });

  it('has no active tab after closing the only one', () => {
    open();

    tabs.closeActive();

    expect(tabs.tabs()).toEqual([]);
    expect(tabs.activeId()).toBeNull();
  });

  it('ignores closing or selecting an unknown tab', () => {
    const first = open();

    tabs.close('nope');
    tabs.select('nope');

    expect(tabs.tabs()).toHaveLength(1);
    expect(tabs.activeId()).toBe(first.id);
  });

  it('selects by position, with 9 meaning the last tab', () => {
    for (let index = 0; index < 4; index++) {
      open();
    }

    tabs.selectPosition(2);
    expect(tabs.active()?.title).toBe('Query 2');

    tabs.selectPosition(9);
    expect(tabs.active()?.title).toBe('Query 4');

    tabs.selectPosition(7);
    expect(tabs.active()?.title).toBe('Query 4');
  });

  it('closes everything on reset', () => {
    open();
    open();

    tabs.reset();

    expect(tabs.tabs()).toEqual([]);
    expect(tabs.activeId()).toBeNull();
  });

  it('selects the tab of a query that is already open instead of opening it twice', () => {
    const first = open();
    open();

    tabs.openQuery({ id: 'q1', name: 'Query 1' });

    expect(tabs.tabs()).toHaveLength(2);
    expect(tabs.activeId()).toBe(first.id);
  });

  it('retitles an open tab and bumps the generation on reset', () => {
    const tab = open();
    tabs.retitle(tab.id, 'Renamed');
    expect(titles()).toEqual(['Renamed']);

    const before = tabs.generation();
    tabs.reset();
    expect(tabs.generation()).toBe(before + 1);
  });

  describe('closing a tab with unsaved changes', () => {
    let dirty: Set<string>;

    beforeEach(() => {
      dirty = new Set();
      tabs.addCloseGuard((id) => dirty.has(id));
    });

    it('closes a tab without changes at once', () => {
      const tab = open();

      tabs.requestClose(tab.id);

      expect(tabs.tabs()).toEqual([]);
      expect(tabs.closeHeld()).toEqual([]);
    });

    it('holds a tab with changes until the user discards them', () => {
      const tab = open();
      dirty.add(tab.id);

      tabs.requestClose(tab.id);
      expect(titles()).toEqual(['Query 1']);
      expect(tabs.closeHeld()).toEqual([tab]);

      tabs.confirmClose();
      expect(tabs.tabs()).toEqual([]);
      expect(tabs.closeHeld()).toEqual([]);
    });

    it('keeps the tab and shows it when the user cancels', () => {
      const first = open();
      open();
      dirty.add(first.id);

      tabs.closeActive();
      tabs.requestClose(first.id);
      tabs.cancelClose();

      expect(titles()).toEqual(['Query 1']);
      expect(tabs.activeId()).toBe(first.id);
      expect(tabs.closeHeld()).toEqual([]);
    });

    it('gathers several requests in one hold and closes the clean tabs at once (Close Other Tabs)', () => {
      const first = open();
      const second = open();
      const third = open();
      dirty.add(first.id);
      dirty.add(third.id);

      for (const tab of [first, second, third]) {
        tabs.requestClose(tab.id);
      }

      expect(titles()).toEqual(['Query 1', 'Query 3']);
      expect(tabs.closeHeld()).toEqual([first, third]);
      tabs.confirmClose();
      expect(tabs.tabs()).toEqual([]);
    });

    it('applies to ⌘W, and a reset forgets the hold', () => {
      const tab = open();
      dirty.add(tab.id);

      tabs.closeActive();
      expect(tabs.closeHeld()).toEqual([tab]);

      tabs.reset();
      expect(tabs.closeHeld()).toEqual([]);
    });

    it('asks once before leaving every tab, and answers with the choice', async () => {
      const first = open();
      open();
      dirty.add(first.id);

      const leaving = tabs.confirmDiscard();
      expect(tabs.closeHeld()).toEqual([first]);
      tabs.cancelClose();
      await expect(leaving).resolves.toBe(false);

      const again = tabs.confirmDiscard();
      tabs.confirmClose();
      await expect(again).resolves.toBe(true);
    });

    it('leaves the tabs open after a confirmed discard, for the caller to reset once it has left', async () => {
      const first = open();
      dirty.add(first.id);

      const leaving = tabs.confirmDiscard();
      tabs.confirmClose();

      await expect(leaving).resolves.toBe(true);
      expect(tabs.tabs()).toEqual([first]);
      expect(tabs.closeHeld()).toEqual([]);
    });

    it('lets the workspace leave at once when nothing is unsaved', async () => {
      open();
      await expect(tabs.confirmDiscard()).resolves.toBe(true);
      expect(tabs.closeHeld()).toEqual([]);
    });
  });
});
