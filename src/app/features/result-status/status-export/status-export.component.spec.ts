import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { ExportMenuComponent } from '@export/export-menu/export-menu.component';
import { finishedRun } from '@results/testing/finished-run';
import { makeColumn } from '@core/ipc/testing/make-column';
import { TableViewsService } from '@structure/table-views.service';
import { WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { StatusExportComponent } from './status-export.component';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { TableView } from '@core/ipc/sessions/browse/table-view';

const TABLE_VIEW: TableView = { sort: [{ column: 'id', direction: 'desc' }], filter: 'id > 1' };

const queryTab = { kind: 'query', id: 'query:1', title: 'Query 1', queryId: '1' } as WorkspaceTab;
const tableTab = {
  kind: 'table',
  id: 'table:1',
  title: 'items',
  table: { schema: 'public', table: 'items' },
} as WorkspaceTab;

describe('StatusExportComponent', () => {
  const active = signal<WorkspaceTab | null>(null);
  const queryRun = signal<QueryRun | null>(null);
  const tableRun = signal<QueryRun | null>(null);
  const view = signal<'data' | 'structure'>('data');

  beforeEach(() => {
    active.set(null);
    queryRun.set(null);
    tableRun.set(null);
    view.set('data');
    TestBed.configureTestingModule({
      providers: [
        { provide: TabsService, useValue: { active } },
        { provide: SessionStateService, useValue: { sessionId: signal('s1') } },
        {
          provide: QuerySessionsService,
          useValue: {
            get: () => ({
              selectedResult: () => {
                const run = queryRun();
                return run === null ? null : { run, request: { sql: 'select 1' } };
              },
            }),
          },
        },
        {
          provide: TableSessionsService,
          useValue: { get: () => ({ run: tableRun, view: () => TABLE_VIEW }) },
        },
        { provide: TableViewsService, useValue: { view: () => view() } },
      ],
    });
  });

  async function render() {
    const fixture = TestBed.createComponent(StatusExportComponent);
    await fixture.whenStable();
    const trigger = () =>
      (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(
        'button[aria-label="Export…"]',
      );
    const menu = () =>
      fixture.debugElement.query(By.directive(ExportMenuComponent))?.componentInstance;
    const settle = () => fixture.whenStable();
    return { trigger, menu, settle };
  }

  const finished = (resultId: string | null) =>
    finishedRun({
      columns: [makeColumn('id', 'int8')],
      rows: [[{ type: 'int', value: 1 }]],
      resultId,
    });

  it('is disabled without a tab', async () => {
    const { trigger, menu } = await render();

    expect(trigger()?.disabled).toBe(true);
    expect(menu()).toBeUndefined();
  });

  it('is disabled for a query tab without a successful result', async () => {
    active.set(queryTab);
    const { trigger, menu } = await render();

    expect(trigger()?.disabled).toBe(true);
    expect(menu()).toBeUndefined();
  });

  it('exports the selected query result with its SQL', async () => {
    active.set(queryTab);
    queryRun.set(await finished('r1'));
    const { trigger, menu } = await render();

    expect(trigger()?.disabled).toBe(false);
    expect(trigger()?.title).toBe('Export…');
    expect(menu().target()).toMatchObject({
      sessionId: 's1',
      origin: { kind: 'query', sql: 'select 1' },
    });
  });

  it('exports a table tab in Data view as that table', async () => {
    active.set(tableTab);
    tableRun.set(await finished(null));
    const { trigger, menu } = await render();

    expect(trigger()?.disabled).toBe(false);
    expect(menu().target().origin).toEqual({
      kind: 'table',
      table: { schema: 'public', table: 'items' },
      view: TABLE_VIEW,
    });
  });

  it('is disabled for a table tab in Structure view', async () => {
    active.set(tableTab);
    tableRun.set(await finished(null));
    view.set('structure');
    const { trigger } = await render();

    expect(trigger()?.disabled).toBe(true);
  });

  it('follows the active tab', async () => {
    active.set(tableTab);
    tableRun.set(await finished(null));
    const { trigger, settle } = await render();
    expect(trigger()?.disabled).toBe(false);

    active.set(null);
    await settle();

    expect(trigger()?.disabled).toBe(true);
  });
});
