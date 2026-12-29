import { signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SqlIpcService } from '@editor/ipc/sql-ipc.service';
import { HistoryPopoverStateService } from '@history/history-popover-state.service';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { QueryTab as QueryTabModel } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { QueryTabComponent } from './query-tab.component';

const connection: ConnectionConfig = {
  id: 'c1',
  name: 'Local',
  engine: 'postgres',
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
};

const stored = {
  id: 'q1',
  connectionId: 'c1',
  name: 'Late shipments',
  sql: '',
  updatedAtMs: 1,
  folderId: null,
};

describe('QueryTabComponent', () => {
  let tab: QueryTabModel;

  beforeEach(() => {
    const sessionState = {
      connection: signal(connection),
      sessionId: signal<string | null>('s1'),
      updateTimeZone: () => undefined,
      onConnected: () => undefined,
      onLeaving: () => undefined,
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: SessionStateService, useValue: sessionState },
        {
          provide: SessionsIpcService,
          useValue: {
            loadSchema: () => Promise.resolve({ schemas: [] }),
            loadColumns: () => Promise.resolve([]),
          },
        },
        {
          provide: SavedQueriesIpcService,
          useValue: {
            list: () => Promise.resolve([stored]),
            save: vi.fn((draft: { name: string; sql: string }) =>
              Promise.resolve({ id: 'q1', connectionId: 'c1', updatedAtMs: 1, ...draft }),
            ),
          },
        },
        {
          provide: SqlIpcService,
          useValue: {
            splitStatements: () => Promise.resolve([]),
            statementAt: () => Promise.resolve(null),
          },
        },
      ],
    });
    tab = TestBed.inject(TabsService).openQuery({ id: 'q1', name: 'Late shipments' });
  });

  async function open(): Promise<ComponentFixture<QueryTabComponent>> {
    const fixture = TestBed.createComponent(QueryTabComponent);
    fixture.componentRef.setInput('tab', tab);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector('.cm-content')).not.toBeNull();
    });
    return fixture;
  }

  it('focuses the editor when the tab opens', async () => {
    const fixture = await open();

    await vi.waitFor(() =>
      expect(document.activeElement).toBe(fixture.nativeElement.querySelector('.cm-content')),
    );
  });

  it('shows the script again when its component is created again for the same tab', async () => {
    const first = await open();
    TestBed.inject(QuerySessionsService).get(tab.id)!.script.set('SELECT 42');
    first.detectChanges();
    await vi.waitFor(() =>
      expect(first.nativeElement.querySelector('.cm-content').textContent).toBe('SELECT 42'),
    );
    // The component goes away without the tab closing, as when the shell re-creates a panel.
    const session = TestBed.inject(QuerySessionsService).get(tab.id)!;
    first.nativeElement.remove();

    const second = await open();

    await vi.waitFor(() =>
      expect(second.nativeElement.querySelector('.cm-content').textContent).toBe('SELECT 42'),
    );
    expect(TestBed.inject(QuerySessionsService).get(tab.id)).toBe(session);
  });

  it("keeps each tab's script apart", async () => {
    const other = TestBed.inject(TabsService).openQuery({ id: 'q2', name: 'Other' });
    TestBed.inject(QuerySessionsService).get(tab.id)!.script.set('SELECT 1');
    TestBed.inject(QuerySessionsService).get(other.id)!.script.set('SELECT 2');

    expect(TestBed.inject(QuerySessionsService).get(tab.id)!.script()).toBe('SELECT 1');
    expect(TestBed.inject(QuerySessionsService).get(other.id)!.script()).toBe('SELECT 2');
  });

  it('toggles the History popover on ⌘Y from anywhere in the tab', async () => {
    const fixture = await open();
    const history = TestBed.inject(HistoryPopoverStateService);

    const event = new KeyboardEvent('keydown', {
      key: 'y',
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    fixture.nativeElement.querySelector('.cm-content').dispatchEvent(event);

    expect(history.isOpen()).toBe(true);
    expect(event.defaultPrevented).toBe(true);
  });

  const pressSave = (fixture: ComponentFixture<QueryTabComponent>): KeyboardEvent => {
    const event = new KeyboardEvent('keydown', {
      key: 's',
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    fixture.nativeElement.querySelector('.cm-content').dispatchEvent(event);
    return event;
  };

  it('saves the script at once on ⌘S, without a dialog, and keeps its session', async () => {
    const fixture = await open();
    const session = TestBed.inject(QuerySessionsService).get(tab.id)!;
    await vi.waitFor(() => expect(TestBed.inject(SavedQueriesService).queries().length).toBe(1));
    session.script.set('select 1');

    const event = pressSave(fixture);

    expect(event.defaultPrevented).toBe(true);
    await vi.waitFor(() =>
      expect(TestBed.inject(SavedQueriesIpcService).save).toHaveBeenCalledWith({
        connectionId: 'c1',
        id: 'q1',
        name: 'Late shipments',
        sql: 'select 1',
      }),
    );
    expect(TestBed.inject(QuerySessionsService).get(tab.id)).toBe(session);
  });

  it('shows a small inline error when the save fails', async () => {
    const fixture = await open();
    await vi.waitFor(() => expect(TestBed.inject(SavedQueriesService).queries().length).toBe(1));
    vi.mocked(TestBed.inject(SavedQueriesIpcService).save).mockRejectedValueOnce({
      kind: 'savedQueriesIo',
    });
    TestBed.inject(QuerySessionsService).get(tab.id)!.script.set('select 1');

    pressSave(fixture);

    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector('.save-error')?.textContent).toContain(
        'tries again when you edit it',
      );
    });
  });
});
