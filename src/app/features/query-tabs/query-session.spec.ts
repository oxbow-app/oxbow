import { IpcError } from '@core/ipc/errors/ipc-error';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';
import { ServerMessage } from '@core/ipc/sessions/run/query-summary';
import { StartedRun } from '@core/ipc/sessions/run/query-run-start';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { MoreFetcher } from '@core/ipc/sessions/run/more-fetcher';
import { StatementRequest } from '@editor/models/statement-request';
import { EditTarget } from '@core/ipc/sessions/run/edit-target';
import { PendingChange } from '@row-edits/ipc/pending-change';
import { TableRef } from '@core/ipc/common/table-ref';
import { Cell } from '@core/ipc/common/cell';
import { signal } from '@angular/core';
import { MESSAGES_TAB_ID } from './messages-tab-id';
import { StatementResult } from '@query-tabs/models/statement-result';
import { QuerySession } from './query-session';

type Outcome =
  | { kind: 'rows'; columns: ColumnMeta[]; rows: Row[]; editTarget?: EditTarget }
  | {
      kind: 'affected';
      count: number;
      messages?: ServerMessage[];
      changesSchema?: boolean;
    }
  | { kind: 'error'; error: IpcError };

const ID: ColumnMeta = { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true };

function started(
  rowsReturned: number,
  rowsAffected: number | null,
  messages: ServerMessage[] = [],
): StartedRun {
  return {
    summary: {
      rowsReturned,
      rowsAffected,
      elapsedMs: 4,
      timeZone: 'UTC',
      stoppedEarly: false,
      messages,
    },
    pageSize: 100,
    offset: 0,
    rowsBuffered: rowsReturned,
    truncated: false,
    atMemoryLimit: false,
    fetchMore: null,
    hasMore: false,
    stableOrder: null,
    keyColumns: [],
    editable: false,
    editTarget: null,
    columnSources: [],
    resultId: 'result-1',
    changesSchema: false,
    sorter: null,
    loader: {
      buffered: true,
      load: (offset: number) => Promise.resolve({ rows: [], hasMore: false, offset }),
      release: () => Promise.resolve(),
    },
  };
}

function fakeRun(
  outcome: Outcome,
  cancel: () => Promise<void> = () => Promise.resolve(),
): QueryRun {
  return new QueryRun(async (onEvent) => {
    if (outcome.kind === 'error') {
      throw outcome.error;
    }
    if (outcome.kind === 'affected') {
      const changesSchema = outcome.changesSchema ?? false;
      return { ...started(0, outcome.count, outcome.messages), changesSchema };
    }
    onEvent({ kind: 'columns', columns: outcome.columns });
    onEvent({ kind: 'rows', rows: outcome.rows });
    const editTarget = outcome.editTarget ?? null;
    return {
      ...started(outcome.rows.length, null),
      editable: editTarget !== null,
      editTarget,
      keyColumns: editTarget?.keyColumns ?? [],
    };
  }, cancel);
}

const request = (sql: string, start = 0): StatementRequest => ({
  sql,
  span: { start, end: start + sql.length },
});

describe('QuerySession', () => {
  let outcomes: Outcome[];
  /** Runs to hand out before falling back to `outcomes`. */
  let runs: QueryRun[];
  let ran: string[];
  let zones: (string | null)[];
  let schemaChanges: number;
  let applied: { table: TableRef; changes: PendingChange[] }[];
  let applyEdits: () => Promise<{ rowsAffected: number }>;
  let session: QuerySession;
  /** The parameters the backend finds in the statements asked about. */
  let parameterNames: string[];
  /** The parameter values each statement ran with. */
  let bound: (Readonly<Record<string, Cell>> | undefined)[];
  /** Whether each statement ran allowing the server to end the open transaction before it. */
  let allowed: (boolean | undefined)[];

  beforeEach(() => {
    applied = [];
    applyEdits = () => Promise.resolve({ rowsAffected: 1 });
    outcomes = [];
    runs = [];
    ran = [];
    zones = [];
    schemaChanges = 0;
    parameterNames = [];
    bound = [];
    allowed = [];
    session = new QuerySession({
      ipc: {
        runStatement: (_sessionId, sql, _params, _pageSize, parameters, allowImplicitCommit) => {
          ran.push(sql);
          bound.push(parameters);
          allowed.push(allowImplicitCommit);
          const outcome = outcomes.shift() ?? { kind: 'affected', count: 0 };
          return runs.shift() ?? fakeRun(outcome);
        },
        cancel: () => Promise.resolve(),
      },
      edits: {
        applyEdits: (_sessionId, table, changes) => {
          applied.push({ table, changes });
          return applyEdits();
        },
        previewEdits: () => Promise.resolve([{ sql: '', params: [], rendered: 'UPDATE people' }]),
      },
      pageSize: () => 100,
      sessionId: () => 'session-1',
      plans: { explain: () => Promise.reject(new Error('no plan in this spec')) },
      defaultSchema: () => 'public',
      updateTimeZone: (zone) => zones.push(zone),
      schemaChanged: () => schemaChanges++,
      parameterNames: () => Promise.resolve(parameterNames),
    });
  });

  it('asks for parameter values before running statements that use them, and runs nothing yet', async () => {
    parameterNames = ['id'];

    await session.execute([request('select * from t where id = :id')]);

    expect(ran).toEqual([]);
    expect(session.pendingParameters()?.names).toEqual(['id']);
    expect(session.canRun()).toBe(false);
  });

  it('runs with the values given, sent apart from the SQL, and remembers them for the tab', async () => {
    parameterNames = ['id', 'name'];
    await session.execute([request('select * from t where id = :id and name = :name')]);

    await session.runWithParameters([
      { name: 'id', type: 'number', value: '7' },
      { name: 'name', type: 'null', value: 'ignored' },
    ]);

    expect(ran).toEqual(['select * from t where id = :id and name = :name']);
    expect(bound).toEqual([{ id: { type: 'int', value: 7 }, name: { type: 'null' } }]);
    expect(session.pendingParameters()).toBeNull();
    expect(session.parameterValues().get('id')).toEqual({ name: 'id', type: 'number', value: '7' });
  });

  it('runs nothing when the parameters are cancelled', async () => {
    parameterNames = ['id'];
    await session.execute([request('select :id')]);

    session.cancelParameters();

    expect(ran).toEqual([]);
    expect(session.pendingParameters()).toBeNull();
  });

  it('does not ask about parameters when no statement has a colon or a question mark', async () => {
    parameterNames = ['never'];

    await session.execute([request('select 1')]);

    expect(ran).toEqual(['select 1']);
    expect(bound).toEqual([undefined]);
  });

  describe('a schema change that would commit the open transaction', () => {
    const refused: Outcome = {
      kind: 'error',
      error: { kind: 'transactionRefused', reason: 'implicitCommit' },
    };
    const script = [
      request('update t set a = 1'),
      request('alter table t add b int'),
      request('select 1'),
    ];

    it('stops before it and asks, keeping the results before it', async () => {
      outcomes = [{ kind: 'affected', count: 1 }, refused];

      await session.execute(script);

      expect(ran).toEqual(['update t set a = 1', 'alter table t add b int']);
      expect(session.pendingImplicitCommit()?.from).toBe(1);
      expect(session.results().map((result) => result.label)).toEqual(['1. UPDATE']);
      expect(session.canRun()).toBe(false);
    });

    it('runs it and the rest once the user accepts', async () => {
      outcomes = [{ kind: 'affected', count: 1 }, refused];
      await session.execute(script);

      await session.runWithImplicitCommit();

      expect(ran.slice(2)).toEqual(['alter table t add b int', 'select 1']);
      expect(allowed.slice(2)).toEqual([true, false]);
      expect(session.results().map((result) => result.label)).toEqual([
        '1. UPDATE',
        '2. ALTER',
        '3. SELECT',
      ]);
      expect(session.pendingImplicitCommit()).toBeNull();
    });

    it('runs nothing more when the user cancels', async () => {
      outcomes = [{ kind: 'affected', count: 1 }, refused];
      await session.execute(script);

      session.cancelImplicitCommit();

      expect(ran).toHaveLength(2);
      expect(session.pendingImplicitCommit()).toBeNull();
      expect(session.messages().at(-1)).toMatchObject({ kind: 'cancelled', label: '2. ALTER' });
    });
  });

  it('says the schema changed after a statement that changes it, and only then', async () => {
    outcomes = [
      { kind: 'affected', count: 0, changesSchema: true },
      { kind: 'affected', count: 2 },
    ];

    await session.execute([
      request('create table t (id int)'),
      request('insert into t values (1), (2)'),
    ]);

    expect(schemaChanges).toBe(1);
  });

  it('runs every statement in order, each in a result labelled by its first keyword', async () => {
    outcomes = [
      { kind: 'rows', columns: [ID], rows: [[{ type: 'int', value: 1 }]] },
      { kind: 'affected', count: 3 },
    ];

    await session.execute([request('select id from t'), request('update t set a = 1', 20)]);

    expect(ran).toEqual(['select id from t', 'update t set a = 1']);
    expect(session.results().map((result) => result.label)).toEqual(['1. SELECT', '2. UPDATE']);
    expect(
      session.messages().map((message) => message.kind === 'succeeded' && message.text),
    ).toEqual(['1 row', '3 rows affected']);
    expect(session.selectedResult()?.label).toBe('1. SELECT');
    expect(zones).toEqual(['UTC', 'UTC']);
    expect(session.running()).toBe(false);
  });

  it('carries the server messages of a statement into its Messages line', async () => {
    const notice: ServerMessage = {
      severity: 'NOTICE',
      message: 'table "nope" does not exist, skipping',
      detail: null,
      hint: null,
      code: '00000',
    };
    outcomes = [{ kind: 'affected', count: 0, messages: [notice] }];

    await session.execute([request('drop table if exists nope')]);

    const [message] = session.messages();
    expect(message.kind === 'succeeded' && message.serverMessages).toEqual([notice]);
  });

  it('stops at the first failure, marks its span and keeps the results before it', async () => {
    outcomes = [
      { kind: 'affected', count: 1 },
      { kind: 'error', error: { kind: 'query', message: 'syntax error', code: '42601' } },
    ];

    await session.execute([
      request('delete from t'),
      request('selec 1', 15),
      request('select 2', 25),
    ]);

    expect(ran).toEqual(['delete from t', 'selec 1']);
    expect(session.results()).toHaveLength(2);
    expect(session.results()[0].run.status()).toBe('succeeded');
    expect(session.errorMark()).toEqual({ span: { start: 15, end: 22 } });
    expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
    const failure = session.messages().at(-1);
    expect(failure?.kind === 'failed' && failure.error.detail).toBe('syntax error');
  });

  it('replaces the previous results and frees them on the next run', async () => {
    await session.execute([request('update t set a = 1')]);
    const previous = session.results()[0].run;
    const dispose = vi.spyOn(previous, 'dispose');

    await session.execute([request('update t set a = 2')]);

    expect(dispose).toHaveBeenCalled();
    expect(session.results()).toHaveLength(1);
    expect(session.results()[0].run).not.toBe(previous);
  });

  it('keeps the first result open while the rest of the run adds tabs', async () => {
    await session.execute([request('select 1'), request('select 2', 20), request('select 3', 40)]);

    expect(session.results()).toHaveLength(3);
    expect(session.selectedId()).toBe(session.results()[0].id);
  });

  it('keeps the tab the user picks during a run', async () => {
    const running = session.execute([
      request('select 1'),
      request('select 2', 20),
      request('select 3', 40),
    ]);
    await vi.waitFor(() => expect(session.results().length).toBeGreaterThan(0));
    session.select(MESSAGES_TAB_ID);

    await running;

    expect(session.results()).toHaveLength(3);
    expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
  });

  it('closes a result, frees it and selects its neighbor', async () => {
    await session.execute([request('update t set a = 1'), request('update t set a = 2', 20)]);
    const [first, second] = session.results();
    const dispose = vi.spyOn(first.run, 'dispose');
    session.select(first.id);

    session.closeResult(first.id);

    expect(dispose).toHaveBeenCalled();
    expect(session.results()).toEqual([second]);
    expect(session.selectedId()).toBe(second.id);
    session.closeResult(second.id);
    expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
  });

  it('closes every result but one and selects it', async () => {
    await session.execute([
      request('update t set a = 1'),
      request('update t set a = 2', 20),
      request('update t set a = 3', 40),
    ]);
    const [first, second, third] = session.results();
    session.select(first.id);

    session.closeOtherResults(second.id);

    expect(session.results()).toEqual([second]);
    expect(session.selectedId()).toBe(second.id);
    expect(third.run.status()).toBe('succeeded');
  });

  it('closes all results and falls back to Messages', async () => {
    await session.execute([request('update t set a = 1'), request('update t set a = 2', 20)]);
    const [first] = session.results();
    session.select(first.id);

    session.closeAllResults();

    expect(session.results()).toEqual([]);
    expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
  });

  describe('results with unsaved grid edits', () => {
    const edit = (result: StatementResult): void => result.unsavedEdits.set(signal(true));

    it('asks before a new run replaces them, and runs once the user discards them', async () => {
      await session.execute([request('select 1')]);
      edit(session.results()[0]);

      await session.execute([request('select 2')]);

      expect(ran).toEqual(['select 1']);
      expect(session.pendingDiscard()?.count).toBe(1);
      session.confirmDiscard();
      await vi.waitFor(() => expect(ran).toEqual(['select 1', 'select 2']));
      expect(session.pendingDiscard()).toBeNull();
    });

    it('keeps the result open when the user keeps the edits', async () => {
      await session.execute([request('select 1')]);
      const [result] = session.results();
      edit(result);

      session.closeResult(result.id);
      session.cancelDiscard();

      expect(session.results()).toEqual([result]);
      expect(session.pendingDiscard()).toBeNull();
    });

    it('asks once when closing several results, counting the edited ones', async () => {
      await session.execute([
        request('select 1'),
        request('select 2', 20),
        request('select 3', 40),
      ]);
      const [first, second] = session.results();
      edit(first);
      edit(second);

      session.closeAllResults();

      expect(session.results()).toHaveLength(3);
      expect(session.pendingDiscard()?.count).toBe(2);
      session.confirmDiscard();
      expect(session.results()).toEqual([]);
    });

    it('closes at once what has no unsaved edits', async () => {
      await session.execute([request('select 1'), request('select 2', 20)]);
      const [first, second] = session.results();
      edit(first);

      session.closeResult(second.id);

      expect(session.results()).toEqual([first]);
      expect(session.pendingDiscard()).toBeNull();
    });
  });

  it('looks as before the first run once Messages and every result are closed', async () => {
    await session.execute([request('select 1')]);
    const [result] = session.results();
    session.select(MESSAGES_TAB_ID);

    session.closeMessages();
    expect(session.messages()).toEqual([]);
    expect(session.selectedId()).toBe(result.id);
    expect(session.pristine()).toBe(false);

    session.closeResult(result.id);
    expect(session.pristine()).toBe(true);
  });

  it('keeps a transposed result by its statement after another tab closes', async () => {
    await session.execute([request('select 1'), request('select 2', 20)]);
    const [first, second] = session.results();
    second.transposed.set(true);
    session.closeResult(first.id);

    await session.execute([request('select 1'), request('select 2', 20)]);

    expect(session.results().map((result) => result.transposed())).toEqual([false, true]);
  });

  it('ignores a second run while one is in flight', async () => {
    const first = session.execute([request('update t set a = 1')]);
    const second = session.execute([request('update t set a = 2')]);
    await Promise.all([first, second]);

    expect(ran).toEqual(['update t set a = 1']);
  });

  it('skips the remaining statements after Stop', async () => {
    const running = session.execute([request('update t set a = 1'), request('update t set a = 2')]);
    session.stop();
    await running;

    expect(ran).toEqual(['update t set a = 1']);
  });

  it('stops a fetch past the row cap when nothing runs, and keeps what it read', async () => {
    let finish = (): void => undefined;
    let cancels = 0;
    const fetchMore: MoreFetcher = () =>
      new Promise((resolve) => {
        finish = () =>
          resolve({ rowsBuffered: 20, truncated: true, canFetchMore: true, atMemoryLimit: false });
      });
    runs = [
      new QueryRun(
        () => Promise.resolve({ ...started(0, null), rowsBuffered: 10, fetchMore }),
        () => {
          cancels++;
          finish();
          return Promise.resolve();
        },
      ),
    ];
    await session.execute([request('select * from big')]);
    const run = session.results()[0].run;
    const fetching = run.fetchMore(null);

    expect(session.canStop()).toBe(true);
    session.stop();
    await fetching;

    expect(cancels).toBe(1);
    expect(run.rowsBuffered()).toBe(20);
    expect(session.canStop()).toBe(false);
  });

  describe('editing a result of one table', () => {
    const LABEL: ColumnMeta = {
      name: 'label',
      typeName: 'text',
      nullable: null,
      isPrimaryKey: false,
    };
    const target: EditTarget = {
      schema: 'public',
      table: 'people',
      columns: ['id', 'name'],
      keyColumns: ['id'],
    };
    const rename: PendingChange = {
      kind: 'update',
      key: [['id', { type: 'int', value: 1 }]],
      set: [['label', { type: 'text', value: 'Grace' }]],
      defaults: [],
    };
    const people = (): Outcome => ({
      kind: 'rows',
      columns: [ID, LABEL],
      rows: [
        [
          { type: 'int', value: 1 },
          { type: 'text', value: 'Ada' },
        ],
      ],
      editTarget: target,
    });

    async function runPeople() {
      outcomes = [people(), people()];
      await session.execute([request('select id, name as label from people')]);
      return session.results()[0];
    }

    it('saves to the table under its column names and shows the result again', async () => {
      const result = await runPeople();
      expect(result.run.editable()).toBe(true);

      await expect(session.saveEdits(result, [rename])).resolves.toBe(true);

      expect(applied).toEqual([
        {
          table: { schema: 'public', table: 'people' },
          changes: [{ ...rename, set: [['name', { type: 'text', value: 'Grace' }]] }],
        },
      ]);
      expect(ran).toEqual([
        'select id, name as label from people',
        'select id, name as label from people',
      ]);
      const shown = session.results()[0];
      expect(shown.id).toBe(result.id);
      expect(shown.run).not.toBe(result.run);
      expect(shown.saving()).toBe(false);
    });

    it('keeps the edits and says why when saving fails', async () => {
      applyEdits = () => Promise.reject({ kind: 'rowCountMismatch', index: 0, rowsAffected: 2 });
      const result = await runPeople();

      await expect(session.saveEdits(result, [rename])).resolves.toBe(false);

      expect(result.saveError()?.title).toContain('didn’t match exactly one row');
      expect(ran).toHaveLength(1);
    });
  });

  describe('driving the editor', () => {
    function editorPort() {
      return {
        runCurrentStatement: vi.fn().mockResolvedValue(undefined),
        runAllStatements: vi.fn().mockResolvedValue(undefined),
        explainCurrentStatement: vi.fn().mockResolvedValue(undefined),
        formatScript: vi.fn().mockResolvedValue(undefined),
        insertAtCursor: vi.fn(),
        insertAndRun: vi.fn().mockResolvedValue(undefined),
      };
    }

    it('formats, inserts and runs history statements through the attached editor', () => {
      const editor = editorPort();
      session.attachEditor(editor);

      session.format();
      session.insertText('select 1');
      session.insertAndRun('select 2');

      expect(editor.formatScript).toHaveBeenCalledOnce();
      expect(editor.insertAtCursor).toHaveBeenCalledWith('select 1');
      expect(editor.insertAndRun).toHaveBeenCalledWith('select 2');
    });

    it('does nothing without an editor', () => {
      expect(() => {
        session.format();
        session.insertText('select 1');
        session.insertAndRun('select 2');
      }).not.toThrow();
    });

    it('reports a format failure in Messages', () => {
      session.reportFormatError('Parse error at token: ;');

      expect(session.messages()).toMatchObject([
        { kind: 'failed', label: 'Format', error: { detail: 'Parse error at token: ;' } },
      ]);
      expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
    });
  });
});
