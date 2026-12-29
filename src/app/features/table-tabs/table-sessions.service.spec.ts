import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { TabsService } from '@tabs/tabs.service';
import { TableSessionsService } from './table-sessions.service';

describe('TableSessionsService', () => {
  it('holds the close of a table tab while its grid has pending edits', () => {
    const tabs = TestBed.inject(TabsService);
    const sessions = TestBed.inject(TableSessionsService);
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    const pending = signal(true);
    sessions.get(tab.id)!.bindLocked(pending);

    tabs.requestClose(tab.id);
    expect(tabs.closeHeld()).toEqual([tab]);
    tabs.cancelClose();

    pending.set(false);
    tabs.requestClose(tab.id);
    expect(tabs.tabs()).toEqual([]);
  });
});
