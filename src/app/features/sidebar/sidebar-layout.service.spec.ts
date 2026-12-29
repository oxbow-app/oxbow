import { TestBed } from '@angular/core/testing';
import { SidebarLayoutService } from '@sidebar/sidebar-layout.service';

describe('SidebarLayoutService', () => {
  afterEach(() => localStorage.removeItem('oxbow.sidebarSections'));

  it('keeps a layout saved before the Objects section existed, giving Objects its defaults', () => {
    localStorage.setItem(
      'oxbow.sidebarSections',
      JSON.stringify({
        collapsed: { tables: false, views: true, queries: false },
        weights: { tables: 5, views: 1, queries: 2 },
      }),
    );

    const layout = TestBed.inject(SidebarLayoutService).layout();

    expect(layout.collapsed).toEqual({
      tables: false,
      views: true,
      objects: false,
      queries: false,
    });
    expect(layout.weights).toEqual({ tables: 5, views: 1, objects: 1.5, queries: 2 });
  });

  it('falls back to the defaults for a malformed layout', () => {
    localStorage.setItem(
      'oxbow.sidebarSections',
      JSON.stringify({ collapsed: { tables: 'yes' }, weights: { tables: -1 } }),
    );

    expect(TestBed.inject(SidebarLayoutService).layout().weights.tables).toBe(3);
  });
});
