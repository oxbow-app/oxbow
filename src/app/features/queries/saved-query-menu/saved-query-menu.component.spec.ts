import { TestBed } from '@angular/core/testing';
import { NativeMenuIpcService, NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { SavedQueryAction } from '@queries/saved-query-menu/saved-query-action';
import { SavedQueryMenuComponent } from './saved-query-menu.component';

describe('SavedQueryMenuComponent', () => {
  it('shows a native menu under the … button and reports the chosen action', () => {
    const popup = vi.fn<
      (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
    >(async () => undefined);
    TestBed.configureTestingModule({
      providers: [{ provide: NativeMenuIpcService, useValue: { popup } }],
    });
    const fixture = TestBed.createComponent(SavedQueryMenuComponent);
    fixture.componentRef.setInput('queryId', 'q1');
    fixture.componentRef.setInput('name', 'Orders');
    fixture.detectChanges();
    const chosen: SavedQueryAction[] = [];
    fixture.componentInstance.chosen.subscribe((action) => chosen.push(action));

    fixture.nativeElement.querySelector('button[aria-label="More actions for Orders"]').click();

    const [items, at] = popup.mock.lastCall!;
    expect(at).toEqual({ x: expect.any(Number), y: expect.any(Number) });
    const duplicate = items.find((item) => item.kind === 'item' && item.text === 'Duplicate');
    if (duplicate?.kind === 'item') {
      duplicate.choose();
    }
    expect(chosen).toEqual(['duplicate']);
  });

  it('moves the query to another folder, or out of its own', () => {
    const popup = vi.fn<
      (items: readonly NativeMenuItem[], at?: { x: number; y: number }) => Promise<void>
    >(async () => undefined);
    TestBed.configureTestingModule({
      providers: [{ provide: NativeMenuIpcService, useValue: { popup } }],
    });
    const fixture = TestBed.createComponent(SavedQueryMenuComponent);
    fixture.componentRef.setInput('queryId', 'q1');
    fixture.componentRef.setInput('name', 'Orders');
    fixture.componentRef.setInput('folders', [
      { id: 'f1', name: 'Reports', collapsed: false },
      { id: 'f2', name: 'Fixes', collapsed: false },
    ]);
    fixture.componentRef.setInput('folderId', 'f1');
    fixture.detectChanges();
    const moved: (string | null)[] = [];
    fixture.componentInstance.moved.subscribe((folderId) => moved.push(folderId));

    fixture.componentInstance.open();

    const [items] = popup.mock.lastCall!;
    const submenu = items.find((item) => item.kind === 'submenu' && item.text === 'Move to Folder');
    const inside = submenu?.kind === 'submenu' ? submenu.items : [];
    expect(
      inside.map((item) => (item.kind === 'item' ? [item.text, item.enabled] : item.kind)),
    ).toEqual([['Reports', false], ['Fixes', true], 'separator', ['New Folder…', undefined]]);
    const choose = (list: readonly NativeMenuItem[], text: string): void => {
      const item = list.find((candidate) => candidate.kind === 'item' && candidate.text === text);
      if (item?.kind === 'item') {
        item.choose();
      }
    };
    choose(inside, 'Fixes');
    choose(items, 'Remove from Folder');
    expect(moved).toEqual(['f2', null]);
  });
});
