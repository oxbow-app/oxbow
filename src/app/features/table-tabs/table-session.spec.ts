import { NO_ROW_COUNTS } from '@table-tabs/testing/no-row-counts';
import { signal } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { ApplyEditsResult } from '@row-edits/ipc/apply-edits-result';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { TableSession } from './table-session';

const CHANGE: PendingChange = { kind: 'delete', key: [['id', { type: 'int', value: 1 }]] };

function browseRun(load: () => void, failure: IpcError | null = null): QueryRun {
  return new QueryRun(
    async () => {
      if (failure !== null) {
        throw failure;
      }
      return {
        summary: {
          rowsReturned: 0,
          rowsAffected: null,
          elapsedMs: 2,
          timeZone: 'UTC',
          stoppedEarly: false,
          messages: [],
        },
        pageSize: 100,
        offset: 0,
        rowsBuffered: null,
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
          buffered: false,
          load: (offset: number) => {
            try {
              load();
            } catch (failure) {
              return Promise.reject(failure);
            }
            return Promise.resolve({ rows: [], hasMore: false, offset });
          },
          release: () => Promise.resolve(),
        },
      };
    },
    () => Promise.resolve(),
  );
}

describe('TableSession', () => {
  let applyEdits: (changes: PendingChange[]) => Promise<ApplyEditsResult>;
  let reloads: number;
  let remembered: string[];
  let browseFailure: IpcError | null;
  let reloadFailure: IpcError | null;
  let browses: { offset?: number; pageSize?: number; view?: TableView }[];
  let session: TableSession;

  beforeEach(() => {
    reloads = 0;
    remembered = [];
    browseFailure = null;
    reloadFailure = null;
    browses = [];
    applyEdits = () => Promise.resolve({ rowsAffected: 1 });
    session = new TableSession(
      { schema: 'public', table: 'orders' },
      {
        ipc: {
          browseTable: (_sessionId, _schema, _table, options = {}) => {
            browses.push(options);
            return browseRun(() => {
              reloads++;
              if (reloadFailure !== null) {
                throw reloadFailure;
              }
            }, browseFailure);
          },
        },
        edits: {
          applyEdits: (_sessionId, _table, changes) => applyEdits(changes),
          previewEdits: (sessionId, table, changes) =>
            Promise.resolve([
              { sql: `${sessionId} ${table.table} ${changes.length}`, params: [], rendered: '' },
            ]),
        },
        pageSize: () => 100,
        sessionId: () => 'session-1',
        updateTimeZone: () => undefined,
        rememberFilter: (filter) => remembered.push(filter),
        ...NO_ROW_COUNTS,
      },
    );
  });

  it('remembers a filter once its page loaded without error', async () => {
    session.open();
    await session.run()?.finished;
    expect(remembered).toEqual([]);

    session.filterBy('  total > 20 ');
    await session.run()?.finished;

    expect(remembered).toEqual(['total > 20']);
  });

  it('does not remember a sort alone, a cleared filter or a filter that failed', async () => {
    session.open();
    await session.run()?.finished;
    session.sortBy([{ column: 'total', direction: 'desc' }]);
    await session.run()?.finished;
    session.filterBy(null);
    await session.run()?.finished;
    expect(remembered).toEqual([]);

    browseFailure = { kind: 'timedOut', seconds: 30 };
    session.filterBy('nope');
    await session.run()?.finished;

    expect(session.run()?.status()).toBe('failed');
    expect(remembered).toEqual([]);
  });

  it('previews edits on its session and table', async () => {
    await expect(session.previewEdits([CHANGE])).resolves.toEqual([
      { sql: 'session-1 orders 1', params: [], rendered: '' },
    ]);
  });

  it('browses the first page once, on open', async () => {
    session.open();
    session.open();
    await session.run()?.finished;

    expect(browses).toEqual([{ offset: 0, pageSize: 100, view: { sort: [], filter: null } }]);
    expect(session.run()?.editable()).toBe(true);
  });

  it('reloads the page after a successful save', async () => {
    session.open();
    await session.run()?.finished;

    await expect(session.save([CHANGE])).resolves.toBe(true);

    expect(reloads).toBe(1);
    expect(session.saveError()).toBeNull();
    expect(session.saving()).toBe(false);
  });

  it('drops the row count when the filter changes, not when the sort does', async () => {
    session.open();
    await session.rowCount.count();
    expect(session.rowCount.rows()).toBe(0);

    session.sortBy([{ column: 'total', direction: 'desc' }]);
    expect(session.rowCount.rows()).toBe(0);

    session.filterBy('total > 20');
    expect(session.rowCount.rows()).toBeNull();
  });

  it('counts the rows again after saving a delete, not after an update', async () => {
    const countRows = vi.spyOn(NO_ROW_COUNTS.rowsIpc, 'countRows');
    session.open();
    await session.run()?.finished;
    await session.rowCount.count();

    await session.save([
      { kind: 'update', key: [['id', { type: 'int', value: 1 }]], set: [], defaults: [] },
    ]);
    expect(countRows).toHaveBeenCalledTimes(1);

    await session.save([CHANGE]);
    expect(countRows).toHaveBeenCalledTimes(2);
    countRows.mockRestore();
  });

  it('counts the edits as saved when only the reload fails, and says so', async () => {
    session.open();
    await session.run()?.finished;
    reloadFailure = { kind: 'timedOut', seconds: 30 };

    await expect(session.save([CHANGE])).resolves.toBe(true);

    expect(reloads).toBe(1);
    expect(session.saveError()?.title).toContain('were saved, but the page couldn’t be reloaded');
    expect(session.saving()).toBe(false);
  });

  it('keeps the page and reports why a save failed', async () => {
    const failure: IpcError = { kind: 'rowCountMismatch', index: 0, rowsAffected: 0 };
    applyEdits = () => Promise.reject(failure);
    session.open();
    await session.run()?.finished;

    await expect(session.save([CHANGE])).resolves.toBe(false);

    expect(reloads).toBe(0);
    expect(session.saveError()?.title).toContain('didn’t match exactly one row');
  });

  it('does not refresh while the grid holds edits', async () => {
    session.open();
    await session.run()?.finished;
    session.bindLocked(signal(true));

    session.refresh();

    expect(browses).toHaveLength(1);
  });

  it('sorts and filters from the first page, keeping the page size and the rest of the view', async () => {
    session.open();
    await session.run()?.finished;

    session.sortBy([{ column: 'total', direction: 'desc' }]);
    session.filterBy('  total > 20  ');
    session.refresh();

    const view = { sort: [{ column: 'total', direction: 'desc' }], filter: 'total > 20' };
    expect(browses.slice(1)).toEqual([
      { offset: 0, pageSize: 100, view: { sort: view.sort, filter: null } },
      { offset: 0, pageSize: 100, view },
      { offset: 0, pageSize: 100, view },
    ]);
    expect(session.sort()).toEqual(view.sort);
    expect(session.filter()).toBe('total > 20');
  });

  it('clears a blank filter', () => {
    session.filterBy('a = 1');
    session.filterBy('   ');

    expect(session.filter()).toBeNull();
    expect(browses.at(-1)?.view).toEqual({ sort: [], filter: null });
  });

  describe('agent proposals', () => {
    const proposal = (id: string, filter: string | null = '"id" IN (1)'): ChangeProposal => ({
      id,
      client: 'claude-code',
      connectionId: 'c1',
      connectionName: 'Shop',
      database: 'shop',
      table: { schema: 'public', table: 'orders' },
      changes: [CHANGE],
      filter,
    });

    it('starts reviewing right away, filtered to the rows it touches', async () => {
      session.open();
      await session.run()?.finished;

      session.propose(proposal('p1'));

      expect(session.review()).toEqual({ proposal: proposal('p1'), loaded: false, missing: 0 });
      expect(session.queuedProposals()).toEqual([]);
      expect(session.filter()).toBe('"id" IN (1)');
      expect(browses.at(-1)?.view?.filter).toBe('"id" IN (1)');
    });

    it('keeps inserts-only proposals on the current view', async () => {
      session.open();
      await session.run()?.finished;
      session.filterBy('total > 20');

      session.propose(proposal('p1', null));

      expect(session.review()?.proposal.id).toBe('p1');
      expect(session.filter()).toBe('total > 20');
    });

    it('grows the page to hold every row a proposal touches, and keeps it for a small one', async () => {
      session.open();
      await session.run()?.finished;
      const deletes = (count: number): PendingChange[] =>
        Array.from({ length: count }, (_, id) => ({
          kind: 'delete',
          key: [['id', { type: 'int', value: id }]],
        }));
      const inserts: PendingChange[] = Array.from({ length: 300 }, () => ({
        kind: 'insert',
        values: [],
      }));

      session.propose({ ...proposal('p1'), changes: [...deletes(180), ...inserts] });
      expect(browses.at(-1)?.pageSize).toBe(180);

      session.endReview();
      session.propose({ ...proposal('p2'), changes: deletes(3) });
      expect(browses.at(-1)?.pageSize).toBe(100);
    });

    it('queues a proposal while the grid has the user’s own edits, and never touches them', async () => {
      session.open();
      await session.run()?.finished;
      const edits = signal(true);
      session.bindLocked(edits);

      session.propose(proposal('p1'));

      expect(session.review()).toBeNull();
      expect(session.queuedProposals().map((queued) => queued.id)).toEqual(['p1']);
      expect(session.filter()).toBeNull();
      session.reviewNext();
      expect(session.review()).toBeNull();

      edits.set(false);
      session.reviewNext();
      expect(session.review()?.proposal.id).toBe('p1');
      expect(session.queuedProposals()).toEqual([]);
    });

    it('queues a second proposal behind the one under review', async () => {
      session.open();
      await session.run()?.finished;
      session.propose(proposal('p1'));
      session.propose(proposal('p2'));

      expect(session.review()?.proposal.id).toBe('p1');
      expect(session.queuedProposals().map((queued) => queued.id)).toEqual(['p2']);

      session.markReviewLoaded(0);
      session.endReview();
      session.dropProposal('p2');
      expect(session.queuedProposals()).toEqual([]);
    });

    it('saves a loaded proposal through the normal save path', async () => {
      session.open();
      await session.run()?.finished;
      const saved: PendingChange[][] = [];
      applyEdits = (changes) => {
        saved.push(changes);
        return Promise.resolve({ rowsAffected: 1 });
      };
      session.propose(proposal('p1'));
      session.markReviewLoaded(0);

      await session.save([CHANGE]);

      expect(saved).toEqual([[CHANGE]]);
    });
  });

  it('keeps the view while the grid holds edits', async () => {
    session.open();
    await session.run()?.finished;
    session.bindLocked(signal(true));

    session.sortBy([{ column: 'total', direction: 'asc' }]);
    session.filterBy('a = 1');

    expect(browses).toHaveLength(1);
    expect(session.view()).toEqual({ sort: [], filter: null });
  });
});
