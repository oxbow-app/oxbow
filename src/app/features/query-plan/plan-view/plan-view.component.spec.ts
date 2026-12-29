import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import queryPlanFixture from '@core/ipc/testing/fixtures/query-plan.json';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { QueryPlan } from '@query-plan/ipc/query-plan';
import { PlanResult } from '@query-plan/models/plan-result';
import { PlanViewComponent } from './plan-view.component';

const [ANALYZED, UNREADABLE, STEPS_ONLY] = queryPlanFixture as QueryPlan[];

function succeeded(plan: QueryPlan, sql = 'select * from orders'): PlanResult {
  return {
    request: { sql, span: { start: 0, end: sql.length } },
    analyze: plan.analyzed,
    status: 'succeeded',
    plan,
    error: null,
  };
}

@Component({
  imports: [PlanViewComponent],
  template: `<app-plan-view
    [result]="result()"
    [busy]="busy()"
    (analyze)="analyzed = analyzed + 1"
  />`,
})
class Host {
  readonly result = signal<PlanResult>(succeeded(ANALYZED));
  readonly busy = signal(false);
  analyzed = 0;
}

describe('PlanViewComponent', () => {
  let fixture: ComponentFixture<Host>;
  let create: ReturnType<typeof vi.fn>;

  const text = () => (fixture.nativeElement as HTMLElement).textContent ?? '';
  const button = (label: string) =>
    Array.from<HTMLButtonElement>(fixture.nativeElement.querySelectorAll('button')).find(
      (candidate) =>
        candidate.textContent?.includes(label) || candidate.getAttribute('aria-label') === label,
    );

  async function show(result: PlanResult): Promise<void> {
    fixture.componentInstance.result.set(result);
    await fixture.whenStable();
  }

  beforeEach(async () => {
    create = vi.fn().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [{ provide: SavedQueriesService, useValue: { create } }],
    });
    fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
  });

  it('shows the plan as a tree with its totals', () => {
    expect(text()).toContain('Actual Plan');
    expect(text()).toContain('Ran in 5.75 ms');
    expect(text()).toContain('Seq Scan');
    expect(text()).toContain('Reads all 40,000 rows of the table');
    expect(fixture.nativeElement.querySelector('[role="tree"]')).not.toBeNull();
  });

  it('says an estimated plan ran nothing', async () => {
    await show(succeeded({ ...ANALYZED, analyzed: false, executionMs: null, planningMs: null }));

    expect(text()).toContain('Estimated Plan');
    expect(text()).toContain('Nothing was run');
  });

  it('offers Explain Analyze for a statement that reads', () => {
    button('Explain Analyze')?.click();

    expect(fixture.componentInstance.analyzed).toBe(1);
  });

  it('never offers Explain Analyze for a write', async () => {
    await show(succeeded({ ...ANALYZED, analyze: 'notARead' }, 'delete from orders'));
    expect(button('Explain Analyze')).toBeUndefined();
    expect(text()).toContain('only offered for statements that read');

    // Even if the backend were to call it a read, a statement that starts with a writing keyword gets none.
    await show(succeeded(ANALYZED, 'delete from orders'));
    expect(button('Explain Analyze')).toBeUndefined();
  });

  it('holds Explain Analyze back while something runs on the session', async () => {
    fixture.componentInstance.busy.set(true);
    await fixture.whenStable();

    expect(button('Explain Analyze')?.disabled).toBe(true);
  });

  it('opens a suggested index in a new query tab instead of running it', () => {
    expect(text()).toContain('reads every row of orders to filter by status');

    button('Open in Editor')?.click();

    expect(create).toHaveBeenCalledWith({
      sql: 'CREATE INDEX "orders_status_idx" ON "public"."orders" ("status");',
    });
  });

  it('copies the plan as the server printed it', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });

    button('Copy Plan')?.click();
    await fixture.whenStable();

    expect(writeText).toHaveBeenCalledWith(ANALYZED.raw);
    expect(button('Copied')).toBeDefined();
  });

  it('shows the text of a plan it could not read as a tree', async () => {
    await show(succeeded(UNREADABLE));

    expect(fixture.nativeElement.querySelector('[role="tree"]')).toBeNull();
    expect(fixture.nativeElement.querySelector('pre')?.textContent).toBe(UNREADABLE.raw);
    expect(text()).toContain('couldn’t read this plan as a tree');
  });

  it('says so when the database only reports the steps', async () => {
    await show(succeeded(STEPS_ONLY));

    expect(text()).toContain('only reports the steps of a plan');
    expect(button('Explain Analyze')).toBeUndefined();
    expect(text()).not.toContain('Est. Rows');
  });

  it('shows why a plan failed', async () => {
    await show({
      ...succeeded(ANALYZED),
      status: 'failed',
      plan: null,
      error: { title: 'The server couldn’t run the statement.', detail: 'syntax error' },
    });

    expect(text()).toContain('The server couldn’t run the statement.');
    expect(text()).toContain('syntax error');
  });
});
