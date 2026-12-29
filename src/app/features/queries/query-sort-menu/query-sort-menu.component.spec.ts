import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { QuerySort } from '@queries/models/query-sort';
import { QuerySortMenuComponent } from '@queries/query-sort-menu/query-sort-menu.component';
import { SavedQueriesService } from '@queries/saved-queries.service';

describe('QuerySortMenuComponent', () => {
  it('checks the current sort and sets the one chosen', async () => {
    const sort = signal<QuerySort>('manual');
    const setSort = vi.fn((next: QuerySort) => sort.set(next));
    TestBed.configureTestingModule({
      providers: [{ provide: SavedQueriesService, useValue: { sort, setSort } }],
    });
    const fixture = TestBed.createComponent(QuerySortMenuComponent);
    const host = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();

    const button = host.querySelector<HTMLButtonElement>('button')!;
    expect(button.getAttribute('aria-label')).toBe('Sort Queries (Manual)');
    button.click();
    await fixture.whenStable();

    const items = () => [...host.querySelectorAll<HTMLElement>('[role="menuitemradio"]')];
    expect(
      items().map((item) => [item.textContent?.trim(), item.getAttribute('aria-checked')]),
    ).toEqual([
      ['Manual', 'true'],
      ['Newest First', 'false'],
      ['Name', 'false'],
    ]);

    items()[2].click();
    await fixture.whenStable();

    expect(setSort).toHaveBeenCalledWith('name');
    expect(button.getAttribute('aria-label')).toBe('Sort Queries (Name)');
  });
});
