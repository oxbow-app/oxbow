import queryPlanFixture from '@core/ipc/testing/fixtures/query-plan.json';
import { PlanNode, QueryPlan } from '@query-plan/ipc/query-plan';
import { hasMeasures } from './has-measures';
import { toPlanRow } from './to-plan-row';

const PLANS = queryPlanFixture as QueryPlan[];
const SORT = PLANS[0].root as PlanNode;
const SQLITE_SCAN = PLANS[2].root as PlanNode;

describe('toPlanRow', () => {
  it('formats a step with its table, conditions, numbers and share', () => {
    const sort = toPlanRow(SORT, new Set());
    const scan = sort.children[0];

    expect(sort).toMatchObject({
      operation: 'Sort',
      table: null,
      index: 'orders_pkey',
      notes: ['Condition: (id = 1)', 'o.total DESC'],
      sharePercent: 25,
      shareText: '25%',
      cost: '760.5',
      time: '5.5 ms',
      depth: 0,
      label: 'Sort',
    });
    expect(scan).toMatchObject({
      operation: 'Seq Scan',
      table: 'orders o',
      notes: ["Filter: (status = 'refunded'::text)"],
      estimatedRows: '8',
      actualRows: '800',
      loops: '1',
      shareText: '75%',
      mostExpensive: true,
      depth: 1,
      label: 'Seq Scan on orders o',
    });
  });

  it('says what is expensive under the step', () => {
    const scan = toPlanRow(SORT, new Set()).children[0];

    expect(scan.warnings).toEqual([
      'Most expensive step',
      '100× more rows than estimated',
      'Reads all 40,000 rows of the table',
    ]);
    expect(toPlanRow(SORT, new Set()).warnings).toEqual(['Didn’t fit in memory and went to disk']);
  });

  it('collapses the steps asked for', () => {
    expect(toPlanRow(SORT, new Set()).expanded).toBe(true);
    expect(toPlanRow(SORT, new Set([0])).expanded).toBe(false);
  });

  it('leaves empty what the engine does not report', () => {
    const scan = toPlanRow(SQLITE_SCAN, new Set());

    expect(scan).toMatchObject({
      sharePercent: null,
      shareText: '',
      estimatedRows: '',
      cost: '',
      time: '',
    });
    expect(hasMeasures(SQLITE_SCAN)).toBe(false);
    expect(hasMeasures(SORT)).toBe(true);
  });

  it('shows a share too small to round as under one percent', () => {
    const node: PlanNode = { ...SORT, share: 0.004, children: [] };

    expect(toPlanRow(node, new Set()).shareText).toBe('<1%');
  });
});
