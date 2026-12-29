import { TestBed } from '@angular/core/testing';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { TableViewsService } from '@structure/table-views.service';
import { finishedRun } from '@results/testing/finished-run';
import { ActiveResultService } from './active-result.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

describe('ActiveResultService', () => {
  it('shows a table tab’s page on Data and nothing on Structure', async () => {
    const run = await finishedRun({ columns: [], rows: [], resultId: null });
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SessionStateService,
          useValue: { sessionId: () => 'session-1', updateTimeZone: () => undefined },
        },
        { provide: SessionsIpcService, useValue: { browseTable: () => run } },
      ],
    });
    const tabs = TestBed.inject(TabsService);
    const views = TestBed.inject(TableViewsService);
    const active = TestBed.inject(ActiveResultService);
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    TestBed.inject(TableSessionsService).get(tab.id)!.open();

    expect(active.state()?.run).toBe(run);

    views.show(tab.id, 'structure');
    expect(active.state()).toBeNull();
  });
});
