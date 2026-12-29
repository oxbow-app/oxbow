import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SavedQuery } from '@queries/ipc/saved-query';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { AUTOSAVE_DELAY_MS, QueryAutosaveService } from './query-autosave.service';
import { SavedQueriesService } from './saved-queries.service';

const saved = (id: string, name: string, sql: string): SavedQuery => ({
  id,
  connectionId: 'c1',
  name,
  sql,
  updatedAtMs: 1,
  folderId: null,
});

describe('QueryAutosaveService', () => {
  let ipc: {
    list: ReturnType<typeof vi.fn>;
    save: ReturnType<typeof vi.fn>;
    delete: ReturnType<typeof vi.fn>;
  };
  let leavingHooks: (() => Promise<void>)[];
  let autosave: QueryAutosaveService;
  let queries: SavedQueriesService;

  const tabs = (): TabsService => TestBed.inject(TabsService);
  const script = (tabId: string) => TestBed.inject(QUERY_SCRIPTS).scriptOf(tabId)!;
  const savedCalls = () => ipc.save.mock.calls.map(([draft]) => draft);

  /** Lets the effect see the edit, then moves the clock. */
  async function elapse(ms: number): Promise<void> {
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(ms);
  }

  /** Types `sql` into the tab, as the editor does. */
  function type(tabId: string, sql: string): void {
    script(tabId).set(sql);
    TestBed.tick();
  }

  async function openFirstQuery(): Promise<string> {
    await vi.advanceTimersByTimeAsync(0);
    queries.open(queries.queries()[0]);
    TestBed.tick();
    return tabs().activeId()!;
  }

  beforeEach(() => {
    vi.useFakeTimers();
    leavingHooks = [];
    ipc = {
      list: vi.fn(async () => [saved('q1', 'Late shipments', 'select 1')]),
      delete: vi.fn(async () => undefined),
      save: vi.fn(async (draft: { id: string; name: string; sql: string }) =>
        saved(draft.id, draft.name, draft.sql),
      ),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: SavedQueriesIpcService, useValue: ipc },
        { provide: SessionsIpcService, useValue: {} },
        {
          provide: SessionStateService,
          useValue: {
            connection: signal({ id: 'c1' }),
            sessionId: signal('s1'),
            updateTimeZone: () => undefined,
            onConnected: () => undefined,
            onLeaving: (hook: () => Promise<void>) => leavingHooks.push(hook),
          },
        },
      ],
    });
    queries = TestBed.inject(SavedQueriesService);
    autosave = TestBed.inject(QueryAutosaveService);
  });

  afterEach(() => vi.useRealTimers());

  it('saves 600 ms after the last keystroke, not before', async () => {
    const tabId = await openFirstQuery();

    type(tabId, 'select 2');
    await elapse(AUTOSAVE_DELAY_MS - 1);
    expect(ipc.save).not.toHaveBeenCalled();

    await elapse(1);
    expect(savedCalls()).toEqual([
      { connectionId: 'c1', id: 'q1', name: 'Late shipments', sql: 'select 2' },
    ]);
    expect(queries.queries()[0].sql).toBe('select 2');
  });

  it('waits again after each keystroke and saves only the final text', async () => {
    const tabId = await openFirstQuery();

    type(tabId, 's');
    await elapse(400);
    type(tabId, 'se');
    await elapse(400);
    type(tabId, 'sel');
    await elapse(AUTOSAVE_DELAY_MS);

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['sel']);
  });

  it('does not save a script that is what was saved', async () => {
    const tabId = await openFirstQuery();

    type(tabId, 'select 2');
    type(tabId, 'select 1');
    await elapse(AUTOSAVE_DELAY_MS * 2);

    expect(ipc.save).not.toHaveBeenCalled();
  });

  it('does not save a query just opened', async () => {
    await openFirstQuery();

    await elapse(AUTOSAVE_DELAY_MS * 2);

    expect(ipc.save).not.toHaveBeenCalled();
  });

  it('saves at once when the tab closes, without waiting for the debounce', async () => {
    const tabId = await openFirstQuery();
    type(tabId, 'select 2');

    tabs().close(tabId);
    await elapse(0);

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['select 2']);
    await elapse(AUTOSAVE_DELAY_MS * 2);
    expect(ipc.save).toHaveBeenCalledTimes(1);
  });

  it('saves at once when the window loses focus', async () => {
    const tabId = await openFirstQuery();
    type(tabId, 'select 2');

    window.dispatchEvent(new Event('blur'));
    await elapse(0);

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['select 2']);
  });

  it('saves every edited tab before the connection is left', async () => {
    const tabId = await openFirstQuery();
    type(tabId, 'select 2');

    await Promise.all(leavingHooks.map((hook) => hook()));

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['select 2']);
  });

  it('flush saves now (⌘S) and the pending debounce does not save again', async () => {
    const tabId = await openFirstQuery();
    type(tabId, 'select 2');

    await autosave.flush(tabId);
    await elapse(AUTOSAVE_DELAY_MS * 2);

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['select 2']);
  });

  it('never blocks typing: edits made while a save is in flight are saved next', async () => {
    const tabId = await openFirstQuery();
    let finish: (() => void) | undefined;
    ipc.save.mockImplementationOnce(
      (draft: { id: string; name: string; sql: string }) =>
        new Promise((resolve) => {
          finish = () => resolve(saved(draft.id, draft.name, draft.sql));
        }),
    );
    type(tabId, 'select 2');
    await elapse(AUTOSAVE_DELAY_MS);
    expect(ipc.save).toHaveBeenCalledTimes(1);

    type(tabId, 'select 22');
    expect(script(tabId)()).toBe('select 22');
    finish?.();
    await elapse(AUTOSAVE_DELAY_MS);

    expect(savedCalls().map((draft) => draft.sql)).toEqual(['select 2', 'select 22']);
  });

  describe('when a save fails', () => {
    it('reports it for the tab and keeps the text', async () => {
      const tabId = await openFirstQuery();
      ipc.save.mockRejectedValueOnce({ kind: 'savedQueriesIo' });

      type(tabId, 'select 2');
      await elapse(AUTOSAVE_DELAY_MS);

      expect(autosave.errorOf('q1')).toContain('couldn’t read or write the saved queries');
      expect(script(tabId)()).toBe('select 2');
      expect(queries.queries()[0].sql).toBe('select 1');
    });

    it('tries again on the next edit and clears the error when it works', async () => {
      const tabId = await openFirstQuery();
      ipc.save.mockRejectedValueOnce({ kind: 'savedQueriesIo' });
      type(tabId, 'select 2');
      await elapse(AUTOSAVE_DELAY_MS);
      expect(autosave.errorOf('q1')).not.toBeNull();
      // No retry loop: nothing more is sent until the user edits again.
      await elapse(AUTOSAVE_DELAY_MS * 5);
      expect(ipc.save).toHaveBeenCalledTimes(1);

      type(tabId, 'select 23');
      await elapse(AUTOSAVE_DELAY_MS);

      expect(ipc.save).toHaveBeenCalledTimes(2);
      expect(savedCalls()[1].sql).toBe('select 23');
      expect(autosave.errorOf('q1')).toBeNull();
    });

    it('tries again on blur', async () => {
      const tabId = await openFirstQuery();
      ipc.save.mockRejectedValueOnce({ kind: 'savedQueriesIo' });
      type(tabId, 'select 2');
      await elapse(AUTOSAVE_DELAY_MS);

      window.dispatchEvent(new Event('blur'));
      await elapse(0);

      expect(ipc.save).toHaveBeenCalledTimes(2);
      expect(autosave.errorOf('q1')).toBeNull();
    });
  });

  it('does not save a query that was deleted', async () => {
    const tabId = await openFirstQuery();
    type(tabId, 'select 2');

    await queries.remove('q1');
    await elapse(AUTOSAVE_DELAY_MS * 2);

    expect(ipc.save).not.toHaveBeenCalled();
  });

  describe('an agent’s SQL', () => {
    const FROM_AGENT = {
      client: 'claude-code',
      title: 'Add isbn',
      summary: { reads: 0, writes: 0, schemaChanges: 1, other: 0 },
      sql: 'alter table books add isbn text',
    };

    async function openAgentTab(): Promise<string> {
      await vi.advanceTimersByTimeAsync(0);
      const tab = tabs().openAgentQuery('d1', 'Add isbn', FROM_AGENT);
      script(tab.id).set(FROM_AGENT.sql);
      TestBed.tick();
      return tab.id;
    }

    beforeEach(() => {
      ipc.save.mockImplementation(async (draft: { id?: string; name: string; sql: string }) =>
        saved(draft.id ?? 'q9', draft.name, draft.sql),
      );
    });

    it('is never saved while the user has not edited it', async () => {
      await openAgentTab();
      await elapse(AUTOSAVE_DELAY_MS * 2);

      window.dispatchEvent(new Event('blur'));
      await elapse(0);

      expect(ipc.save).not.toHaveBeenCalled();
    });

    it('is saved once as a new query under the agent’s title on the first edit, then like any query', async () => {
      const tabId = await openAgentTab();

      type(tabId, 'alter table books add isbn varchar(13)');
      type(tabId, 'alter table books add isbn varchar(17)');
      await elapse(0);

      expect(savedCalls()).toEqual([
        { connectionId: 'c1', name: 'Add isbn', sql: 'alter table books add isbn varchar(13)' },
      ]);
      expect(tabs().tabs()[0]).toMatchObject({ id: tabId, queryId: 'q9', title: 'Add isbn' });

      await elapse(AUTOSAVE_DELAY_MS);

      expect(savedCalls()).toHaveLength(2);
      expect(savedCalls()[1]).toEqual({
        connectionId: 'c1',
        id: 'q9',
        name: 'Add isbn',
        sql: 'alter table books add isbn varchar(17)',
      });
    });
  });
});
