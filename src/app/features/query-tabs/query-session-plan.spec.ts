import queryPlanFixture from '@core/ipc/testing/fixtures/query-plan.json';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { StatementRequest } from '@editor/models/statement-request';
import { QueryPlan } from '@query-plan/ipc/query-plan';
import { MESSAGES_TAB_ID } from './messages-tab-id';
import { PLAN_TAB_ID } from './plan-tab-id';
import { QuerySession } from './query-session';

const PLAN = (queryPlanFixture as QueryPlan[])[0];

const request = (sql: string): StatementRequest => ({ sql, span: { start: 0, end: sql.length } });

describe('QuerySession: the Plan tab', () => {
  let explained: { sql: string; analyze: boolean; defaultSchema: string | null }[];
  let answer: () => Promise<QueryPlan>;
  let cancelled: string[];
  let ran: string[];
  let session: QuerySession;

  beforeEach(() => {
    explained = [];
    cancelled = [];
    ran = [];
    answer = () => Promise.resolve(PLAN);
    session = new QuerySession({
      ipc: {
        runStatement: (_sessionId: string, sql: string) => {
          ran.push(sql);
          throw new Error('a plan never runs a statement through the run command');
        },
        cancel: (sessionId) => {
          cancelled.push(sessionId);
          return Promise.resolve();
        },
      },
      edits: {
        applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
        previewEdits: () => Promise.resolve([]),
      },
      plans: {
        explain: (_sessionId, sql, analyze, defaultSchema) => {
          explained.push({ sql, analyze, defaultSchema });
          return answer();
        },
      },
      pageSize: () => 100,
      sessionId: () => 'session-1',
      defaultSchema: () => 'public',
      updateTimeZone: () => undefined,
      schemaChanged: () => undefined,
      parameterNames: () => Promise.resolve([]),
    });
  });

  it('asks for a plan that runs nothing and shows it in the Plan tab', async () => {
    expect(session.pristine()).toBe(true);

    await session.explain(request('select * from orders'));

    expect(explained).toEqual([
      { sql: 'select * from orders', analyze: false, defaultSchema: 'public' },
    ]);
    expect(ran).toEqual([]);
    expect(session.plan()).toMatchObject({ status: 'succeeded', analyze: false, plan: PLAN });
    expect(session.selectedId()).toBe(PLAN_TAB_ID);
    expect(session.pristine()).toBe(false);
    expect(session.running()).toBe(false);
  });

  it('asks again with run times for the statement the Plan tab shows', async () => {
    await session.explain(request('select 1'));

    session.analyzePlan();
    await Promise.resolve();

    expect(explained.at(-1)).toEqual({ sql: 'select 1', analyze: true, defaultSchema: 'public' });
  });

  it('shows why the plan failed, in the Plan tab', async () => {
    const refused: IpcError = { kind: 'explainRefused', reason: 'analyzeNeedsRead' };
    answer = () => Promise.reject(refused);

    await session.explain(request('delete from orders'), true);

    const plan = session.plan();
    expect(plan?.status).toBe('failed');
    expect(plan?.error?.title).toContain('Nothing was run');
    expect(session.selectedId()).toBe(PLAN_TAB_ID);
  });

  it('cancels a plan that is being read when Stop is pressed', async () => {
    let fail: (error: IpcError) => void = () => undefined;
    answer = () => new Promise((_resolve, reject) => (fail = reject));

    const explaining = session.explain(request('select pg_sleep(60)'), true);
    expect(session.plan()?.status).toBe('running');
    expect(session.canStop()).toBe(true);
    session.stop();
    expect(cancelled).toEqual(['session-1']);
    fail({ kind: 'cancelled' });
    await explaining;

    expect(session.plan()?.status).toBe('cancelled');
    expect(session.running()).toBe(false);
  });

  it('ignores a second plan while one is being read', async () => {
    let finish: (plan: QueryPlan) => void = () => undefined;
    answer = () => new Promise((resolve) => (finish = resolve));

    const first = session.explain(request('select 1'));
    await session.explain(request('select 2'));
    finish(PLAN);
    await first;

    expect(explained.map((call) => call.sql)).toEqual(['select 1']);
  });

  it('closes the Plan tab, but not while its plan is being read', async () => {
    let finish: (plan: QueryPlan) => void = () => undefined;
    answer = () => new Promise((resolve) => (finish = resolve));
    const explaining = session.explain(request('select 1'));

    session.closePlan();
    expect(session.plan()).not.toBeNull();
    finish(PLAN);
    await explaining;
    session.closePlan();

    expect(session.plan()).toBeNull();
    expect(session.selectedId()).toBe(MESSAGES_TAB_ID);
  });
});
