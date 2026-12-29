import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import queryPlanFixture from '@core/ipc/testing/fixtures/query-plan.json';
import { PlanIpcService } from './plan-ipc.service';
import { QueryPlan } from './query-plan';

describe('PlanIpcService', () => {
  afterEach(() => clearMocks());

  it('asks for the plan of a statement on a session', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return queryPlanFixture[0];
    });

    const plan = await TestBed.inject(PlanIpcService).explain('s1', 'SELECT 1', true, 'public');

    expect(calls).toEqual([
      {
        cmd: 'explain_statement',
        args: { sessionId: 's1', sql: 'SELECT 1', analyze: true, defaultSchema: 'public' },
      },
    ]);
    expect(plan.root?.operation).toBe('Sort');
    expect(plan.root?.children[0].flags.map((flag) => flag.kind)).toEqual([
      'mostExpensive',
      'misestimate',
      'fullScan',
    ]);
  });

  it('has a type for every plan the backend sends', () => {
    // Fails to compile when the Rust wire format and `QueryPlan` drift apart.
    const plans = queryPlanFixture as QueryPlan[];

    expect(plans.map((plan) => plan.analyze)).toEqual(['available', 'notARead', 'unsupported']);
    expect(plans[1].root).toBeNull();
    expect(plans[0].suggestions.map((suggestion) => suggestion.reason)).toEqual(['filter', 'join']);
  });
});
