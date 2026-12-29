import { computed, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { RowCountState } from '@table-tabs/models/row-count-state';
import {
  RowCountView,
  TableRowCountComponent,
} from '@table-tabs/table-row-count/table-row-count.component';

/** A counter whose state the test sets, recording what the buttons ask for. */
class FakeCounter implements RowCountView {
  readonly stateValue = signal<RowCountState>({ status: 'idle' });
  readonly calls: string[] = [];

  readonly state = this.stateValue.asReadonly();
  readonly counting = computed(() => this.stateValue().status === 'counting');
  readonly rows = computed(() => {
    const state = this.stateValue();
    if (state.status === 'counted') {
      return state.rows;
    }
    return state.status === 'counting' ? state.previous : null;
  });

  count(): Promise<void> {
    this.calls.push('count');
    return Promise.resolve();
  }

  cancel(): Promise<void> {
    this.calls.push('cancel');
    return Promise.resolve();
  }
}

describe('TableRowCountComponent', () => {
  let fixture: ComponentFixture<TableRowCountComponent>;
  let element: HTMLElement;
  let counter: FakeCounter;

  beforeEach(async () => {
    counter = new FakeCounter();
    fixture = TestBed.createComponent(TableRowCountComponent);
    fixture.componentRef.setInput('counter', counter);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const text = () => element.textContent!.replace(/\s+/g, ' ').trim();
  const action = (label: string) =>
    [...element.querySelectorAll<HTMLButtonElement>('button')].find(
      (button) => button.textContent!.trim() === label,
    );

  it('shows only Count Rows before counting', () => {
    expect(text()).toBe('Count Rows');
    action('Count Rows')!.click();
    expect(counter.calls).toEqual(['count']);
  });

  it('offers Stop while counting', async () => {
    counter.stateValue.set({ status: 'counting', countId: 'c1', previous: null });
    await fixture.whenStable();

    expect(element.querySelector('.total')!.textContent!.trim()).toBe('Counting rows…');
    expect(action('Count Rows')).toBeUndefined();
    action('Stop')!.click();
    expect(counter.calls).toEqual(['cancel']);
  });

  it('shows the exact count, with Count Again', async () => {
    counter.stateValue.set({ status: 'counted', rows: 12345 });
    await fixture.whenStable();

    expect(text()).toBe('12,345 rows Count Again');
  });

  it('says the count failed and lets the user try again', async () => {
    counter.stateValue.set({ status: 'failed', error: { kind: 'timedOut', seconds: 30 } });
    await fixture.whenStable();

    expect(text()).toBe('Couldn’t count the rows. Count Rows');
  });
});
