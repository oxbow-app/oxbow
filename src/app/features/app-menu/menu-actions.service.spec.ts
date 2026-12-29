import { NO_ROW_COUNTS } from '@table-tabs/testing/no-row-counts';
import { signal } from '@angular/core';
import { PLATFORM } from '@shared/platform/platform.token';
import { TableViewsService } from '@structure/table-views.service';
import { TestBed } from '@angular/core/testing';
import { AppIpcService } from '@core/ipc/app/app-ipc.service';
import { MenuIpcService } from '@core/ipc/app/menu-ipc.service';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { StartedRun } from '@core/ipc/sessions/run/query-run-start';
import { SqlFilesService } from '@sql-files/sql-files.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { MenuActionsService } from './menu-actions.service';
import { ConnectionActionsService } from '@connection-actions/connection-actions.service';
import { MESSAGES_TAB_ID } from '@query-tabs/messages-tab-id';
import { QuerySession } from '@query-tabs/query-session';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { TableSession } from '@table-tabs/table-session';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

const ID: ColumnMeta = { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true };

function started(): StartedRun {
  return {
    summary: {
      rowsReturned: 1,
      rowsAffected: null,
      elapsedMs: 1,
      timeZone: 'UTC',
      stoppedEarly: false,
      messages: [],
    },
    pageSize: 100,
    offset: 0,
    rowsBuffered: 1,
    truncated: false,
    atMemoryLimit: false,
    fetchMore: null,
    hasMore: false,
    stableOrder: true,
    keyColumns: ['id'],
    editable: true,
    editTarget: null,
    columnSources: [],
    resultId: null,
    changesSchema: false,
    sorter: null,
    loader: {
      buffered: true,
      load: (offset: number) => Promise.resolve({ rows: [], hasMore: false, offset }),
      release: () => Promise.resolve(),
    },
  };
}

function rowsRun(): QueryRun {
  return new QueryRun(
    async (onEvent) => {
      onEvent({ kind: 'columns', columns: [ID] });
      onEvent({ kind: 'rows', rows: [[{ type: 'int', value: 1 }]] });
      return started();
    },
    () => Promise.resolve(),
  );
}

/** The connection's actions, recorded instead of opening sheets and tabs. */
function fakeConnectionActions(administersServer = false) {
  return {
    administersServer: signal(administersServer),
    searchData: vi.fn(),
    backUp: vi.fn(),
    restore: vi.fn(),
    openServer: vi.fn(),
    disconnect: vi.fn(),
  };
}

const request = (sql: string) => ({ sql, span: { start: 0, end: sql.length } });

describe('MenuActionsService: Transpose', () => {
  let tabs: TabsService;
  let actions: MenuActionsService;
  const create = vi.fn();
  let query: QuerySession;
  let table: TableSession;
  const connected = signal(true);
  let connectionActions: ReturnType<typeof fakeConnectionActions>;

  beforeEach(async () => {
    connected.set(true);
    connectionActions = fakeConnectionActions();
    create.mockClear();
    query = new QuerySession({
      ipc: {
        runStatement: () => rowsRun(),
        cancel: () => Promise.resolve(),
      },
      edits: {
        applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
        previewEdits: () => Promise.resolve([]),
      },
      pageSize: () => 100,
      sessionId: () => 'session-1',
      plans: { explain: () => Promise.reject(new Error('no plan in this spec')) },
      defaultSchema: () => 'public',
      updateTimeZone: () => undefined,
      schemaChanged: () => undefined,
      parameterNames: () => Promise.resolve([]),
    });
    table = new TableSession(
      { schema: 'public', table: 'orders' },
      {
        ipc: {
          browseTable: () => rowsRun(),
        },
        edits: {
          applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
          previewEdits: () => Promise.resolve([]),
        },
        pageSize: () => 100,
        sessionId: () => 'session-1',
        updateTimeZone: () => undefined,
        rememberFilter: () => undefined,
        ...NO_ROW_COUNTS,
      },
    );
    TestBed.configureTestingModule({
      providers: [
        { provide: SessionStateService, useValue: { connected } },
        { provide: ConnectionActionsService, useValue: connectionActions },
        { provide: MenuIpcService, useValue: {} },
        { provide: SqlFilesService, useValue: {} },
        { provide: SavedQueriesService, useValue: { create } },
        {
          provide: QuerySessionsService,
          useValue: { get: (id: string) => (id === 'query:1' ? query : undefined) },
        },
        {
          provide: TableSessionsService,
          useValue: { get: (id: string) => (id.startsWith('table:') ? table : undefined) },
        },
      ],
    });
    tabs = TestBed.inject(TabsService);
    actions = TestBed.inject(MenuActionsService);
    await query.execute([request('select 1'), request('select 2')]);
    table.open();
    await table.run()?.finished;
  });

  it('disables workspace actions on the connections screen even when old tabs still exist', () => {
    tabs.openTable({ schema: 'public', table: 'orders' });
    expect(actions.enabledActions()).toContain('transpose');
    connected.set(false);

    expect(actions.enabledActions()).toEqual([
      'quit',
      'checkForUpdates',
      'openKeyboardShortcuts',
      'actualSize',
      'zoomIn',
      'zoomOut',
    ]);
    actions.perform('transpose');
    actions.perform('newTab');
    expect(table.transposed()).toBe(false);
    expect(create).not.toHaveBeenCalled();
  });

  it('enables only New Tab, Open, Open Anything, Agent Activity and the connection items when connected without an active tab', () => {
    expect(actions.enabledActions()).toEqual([
      'quit',
      'checkForUpdates',
      'openKeyboardShortcuts',
      'actualSize',
      'zoomIn',
      'zoomOut',
      'newTab',
      'openFile',
      'openAnything',
      'openAgentActivity',
      'searchData',
      'backUp',
      'restore',
      'disconnect',
    ]);
  });

  it("offers Processes and Users only when the connection's server has them", () => {
    expect(actions.enabledActions()).not.toContain('openProcesses');
    connectionActions.administersServer.set(true);
    expect(actions.enabledActions()).toContain('openProcesses');
    expect(actions.enabledActions()).toContain('openUsers');
  });

  it('runs the connection items through the connection actions', () => {
    connectionActions.administersServer.set(true);
    actions.perform('searchData');
    actions.perform('backUp');
    actions.perform('restore');
    actions.perform('openProcesses');
    actions.perform('openUsers');
    actions.perform('disconnect');

    expect(connectionActions.searchData).toHaveBeenCalledOnce();
    expect(connectionActions.backUp).toHaveBeenCalledOnce();
    expect(connectionActions.restore).toHaveBeenCalledOnce();
    expect(connectionActions.openServer.mock.calls).toEqual([['processes'], ['users']]);
    expect(connectionActions.disconnect).toHaveBeenCalledOnce();
  });

  it('ignores the connection items on the connections screen', () => {
    connected.set(false);
    actions.perform('searchData');
    actions.perform('disconnect');
    expect(connectionActions.searchData).not.toHaveBeenCalled();
    expect(connectionActions.disconnect).not.toHaveBeenCalled();
  });

  it('disables Transpose in Structure, Messages, diagrams and Agent Activity', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    expect(actions.enabledActions()).toContain('transpose');
    TestBed.inject(TableViewsService).show(tab.id, 'structure');
    expect(actions.enabledActions()).not.toContain('transpose');
    actions.perform('transpose');
    expect(table.transposed()).toBe(false);
    tabs.openQuery({ id: '1', name: 'Query 1' });
    query.select(MESSAGES_TAB_ID);
    expect(actions.enabledActions()).not.toContain('transpose');
    tabs.openDiagram('public');
    expect(actions.enabledActions()).not.toContain('transpose');
    tabs.openAgent();
    expect(actions.enabledActions()).not.toContain('transpose');
  });

  it('toggles the active table tab between its rows and its structure', () => {
    const tab = tabs.openTable({ schema: 'public', table: 'orders' });
    const views = TestBed.inject(TableViewsService);
    expect(actions.enabledActions()).toContain('toggleStructure');

    actions.perform('toggleStructure');
    expect(views.view(tab.id)).toBe('structure');
    actions.perform('toggleStructure');
    expect(views.view(tab.id)).toBe('data');

    tabs.openQuery({ id: '1', name: 'Query 1' });
    expect(actions.enabledActions()).not.toContain('toggleStructure');
  });

  it('disables Transpose for a result without columns', () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    const result = query.selectedResult()!;
    vi.spyOn(result.run, 'columns').mockReturnValue([]);
    expect(actions.enabledActions()).not.toContain('transpose');
    actions.perform('transpose');
    expect(result.transposed()).toBe(false);
  });

  it('enables Run only for a ready editor with SQL in the active query', () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    const runCurrentStatement = vi.fn();
    const runAllStatements = vi.fn();
    const explainCurrentStatement = vi.fn();
    query.script.set('select 1');
    expect(actions.enabledActions()).not.toContain('run');
    query.attachEditor({
      runCurrentStatement,
      runAllStatements,
      explainCurrentStatement,
      formatScript: vi.fn(),
      insertAtCursor: vi.fn(),
      insertAndRun: vi.fn(),
    });
    expect(actions.enabledActions()).toContain('run');
    expect(actions.enabledActions()).toContain('runAll');
    expect(actions.enabledActions()).toContain('explain');

    actions.perform('explain');
    expect(explainCurrentStatement).toHaveBeenCalledOnce();
    expect(actions.enabledActions()).not.toContain('stop');
    actions.perform('run');
    expect(runCurrentStatement).toHaveBeenCalledOnce();
    query.script.set('   ');
    actions.perform('runAll');
    expect(runAllStatements).not.toHaveBeenCalled();
    expect(actions.enabledActions()).not.toContain('runAll');
  });

  it('enables Stop only while the active query is running, then disables it on completion', async () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    const execution = query.execute([request('select 1')]);
    expect(actions.enabledActions()).toContain('stop');
    expect(actions.enabledActions()).not.toContain('run');
    expect(actions.enabledActions()).not.toContain('runAll');
    await execution;
    expect(actions.enabledActions()).not.toContain('stop');
  });

  it('creates a saved query for New Tab, with the focus in its editor', () => {
    actions.perform('newTab');

    expect(create).toHaveBeenCalledWith();
  });

  it('toggles the selected result tab only, and each result tab keeps its own mode', () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    const [first, second] = query.results();
    query.select(second.id);

    actions.perform('transpose');
    expect(second.transposed()).toBe(true);
    expect(first.transposed()).toBe(false);

    query.select(first.id);
    actions.perform('transpose');
    actions.perform('transpose');
    expect(first.transposed()).toBe(false);
    expect(second.transposed()).toBe(true);
  });

  it('toggles the table tab apart from the query tabs', () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    tabs.openTable({ schema: 'public', table: 'orders' });

    actions.perform('transpose');
    expect(table.transposed()).toBe(true);
    expect(query.results().every((result) => !result.transposed())).toBe(true);
  });

  it('does nothing while the Messages tab is selected', () => {
    tabs.openQuery({ id: '1', name: 'Query 1' });
    query.select(MESSAGES_TAB_ID);
    actions.perform('transpose');
    expect(query.results().some((result) => result.transposed())).toBe(false);
  });

  it('toggles on ⌃⌘T in the page, once, and claims the key so the native menu does not repeat it', async () => {
    tabs.openTable({ schema: 'public', table: 'orders' });
    await actions.listen();
    const event = new KeyboardEvent('keydown', {
      key: 't',
      metaKey: true,
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    document.body.dispatchEvent(event);
    expect(table.transposed()).toBe(true);
    expect(event.defaultPrevented).toBe(true);

    document.body.dispatchEvent(
      new KeyboardEvent('keydown', { key: 't', metaKey: true, bubbles: true }),
    );
    expect(table.transposed()).toBe(true);
  });
});

describe('QuerySession: transposed result tabs', () => {
  it('starts each result tab like the one at its position in the previous run', async () => {
    const session = new QuerySession({
      ipc: {
        runStatement: () => rowsRun(),
        cancel: () => Promise.resolve(),
      },
      edits: {
        applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
        previewEdits: () => Promise.resolve([]),
      },
      pageSize: () => 100,
      sessionId: () => 'session-1',
      plans: { explain: () => Promise.reject(new Error('no plan in this spec')) },
      defaultSchema: () => 'public',
      updateTimeZone: () => undefined,
      schemaChanged: () => undefined,
      parameterNames: () => Promise.resolve([]),
    });
    await session.execute([request('select 1'), request('select 2')]);
    session.results()[1].transposed.set(true);

    await session.execute([request('select 1'), request('select 2'), request('select 3')]);

    expect(session.results().map((result) => result.transposed())).toEqual([false, true, false]);
  });
});

describe('MenuActionsService: Quit', () => {
  const quit = vi.fn(async () => undefined);
  let sessionState: { connected: () => boolean; leave: ReturnType<typeof vi.fn> };

  function setUp(connected: boolean, leaves: boolean): MenuActionsService {
    quit.mockClear();
    sessionState = { connected: () => connected, leave: vi.fn(async () => leaves) };
    TestBed.configureTestingModule({
      providers: [
        { provide: MenuIpcService, useValue: { onAction: vi.fn() } },
        { provide: SqlFilesService, useValue: {} },
        { provide: AppIpcService, useValue: { quit } },
        { provide: SessionStateService, useValue: sessionState },
        { provide: ConnectionActionsService, useValue: fakeConnectionActions() },
        { provide: SavedQueriesService, useValue: {} },
      ],
    });
    return TestBed.inject(MenuActionsService);
  }

  it('leaves the workspace (asking and saving) before ending the app', async () => {
    const actions = setUp(true, true);

    actions.perform('quit');

    await vi.waitFor(() => expect(quit).toHaveBeenCalled());
    expect(sessionState.leave).toHaveBeenCalled();
  });

  it('stays open when the user keeps their unsaved edits', async () => {
    const actions = setUp(true, false);

    actions.perform('quit');
    await vi.waitFor(() => expect(sessionState.leave).toHaveBeenCalled());

    expect(quit).not.toHaveBeenCalled();
  });

  it('quits from the start screen too, where every other item does nothing', async () => {
    const actions = setUp(false, true);

    actions.perform('quit');

    await vi.waitFor(() => expect(quit).toHaveBeenCalled());
    expect(sessionState.leave).not.toHaveBeenCalled();
  });
});

describe('MenuActionsService: Settings on the connections screen', () => {
  it('opens Settings with Ctrl+, without a connection on Windows', async () => {
    const openSettings = vi.fn().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [
        { provide: PLATFORM, useValue: 'windows' },
        { provide: SqlFilesService, useValue: {} },
        { provide: AppIpcService, useValue: { openSettings } },
        { provide: SessionStateService, useValue: { connected: () => false } },
        { provide: ConnectionActionsService, useValue: fakeConnectionActions() },
      ],
    });
    const actions = TestBed.inject(MenuActionsService);
    await actions.listen();
    document.body.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: ',',
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
    expect(openSettings).toHaveBeenCalledWith('general');
  });
});
