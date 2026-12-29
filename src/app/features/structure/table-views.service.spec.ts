import { TestBed } from '@angular/core/testing';
import { TabsService } from '@tabs/tabs.service';
import { TableViewsService } from '@structure/table-views.service';

describe('TableViewsService', () => {
  let tabs: TabsService;
  let views: TableViewsService;

  beforeEach(() => {
    tabs = TestBed.inject(TabsService);
    views = TestBed.inject(TableViewsService);
  });

  it('starts every table tab on Data', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });

    expect(views.view(tab.id)).toBe('data');
  });

  it('remembers the view per tab', () => {
    const orders = tabs.openTable({ schema: 'public', table: 'orders' });
    const users = tabs.openTable({ schema: 'public', table: 'users' });

    views.show(orders.id, 'structure');

    expect(views.view(orders.id)).toBe('structure');
    expect(views.view(users.id)).toBe('data');
  });

  it('toggles between Data and Structure', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });

    views.toggle(tab.id);
    expect(views.view(tab.id)).toBe('structure');
    views.toggle(tab.id);
    expect(views.view(tab.id)).toBe('data');
  });

  it('counts refreshes per tab', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });

    views.reload(tab.id);
    views.reload(tab.id);

    expect(views.revision(tab.id)).toBe(2);
  });

  it('forgets the view when the tab closes', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    views.show(tab.id, 'structure');

    tabs.close(tab.id);
    const reopened = tabs.openTable({ schema: 'public', table: 'orders' });

    expect(views.view(reopened.id)).toBe('data');
  });

  it('ignores ids that are not open table tabs', () => {
    const query = tabs.openQuery({ id: '1', name: 'Query 1' });

    views.show(query.id, 'structure');
    views.show('table:public.nope', 'structure');

    expect(views.view(query.id)).toBe('data');
    expect(views.view('table:public.nope')).toBe('data');
  });
});
