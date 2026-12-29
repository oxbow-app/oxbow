import { TestBed } from '@angular/core/testing';
import { ResultsGridComponent } from '@results/grid/results-grid.component';
import { makeWidePage } from '@results/testing/make-wide-page';

/**
 * A full page (500 rows × 30 columns, 15,000 cells) in jsdom. jsdom has no layout or paint, so these numbers
 * measure Angular's rendering and change detection, which is the part the grid's design controls: rows only
 * re-render when their own inputs change. The limits are loose so the test is not flaky on a slow machine;
 * the measured times are logged.
 */
describe('ResultsGridComponent performance (500 × 30)', () => {
  it('renders a full page and moves the selection without re-rendering every row', async () => {
    const page = makeWidePage(500, 30);
    const fixture = TestBed.createComponent(ResultsGridComponent);
    fixture.componentRef.setInput('columns', page.columns);
    fixture.componentRef.setInput('rows', page.rows);
    fixture.componentRef.setInput('keyColumns', ['id']);
    fixture.componentRef.setInput('editable', true);
    const element = fixture.nativeElement as HTMLElement;

    let start = performance.now();
    await fixture.whenStable();
    const renderMs = performance.now() - start;
    expect(element.querySelectorAll('tbody td.cell').length).toBe(15_000);

    const first = element.querySelector<HTMLTableCellElement>('tbody td')!;
    const moves = 50;
    start = performance.now();
    for (let i = 0; i < moves; i++) {
      const active = element.querySelector('tbody td.active')!;
      active.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
      await fixture.whenStable();
    }
    const moveMs = (performance.now() - start) / moves;
    expect(element.querySelector('tbody tr[data-row="50"] td.active')).not.toBeNull();

    start = performance.now();
    first.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', metaKey: true, bubbles: true }));
    await fixture.whenStable();
    const selectAllMs = performance.now() - start;
    expect(element.querySelectorAll('tbody td[aria-selected="true"]').length).toBe(15_000);

    start = performance.now();
    fixture.componentRef.setInput('rows', makeWidePage(500, 30).rows);
    await fixture.whenStable();
    const newPageMs = performance.now() - start;

    console.info(
      `[grid benchmark] first render ${renderMs.toFixed(0)} ms, arrow move ${moveMs.toFixed(1)} ms, ` +
        `select all ${selectAllMs.toFixed(0)} ms, next page ${newPageMs.toFixed(0)} ms`,
    );
    expect(renderMs).toBeLessThan(5_000);
    expect(moveMs).toBeLessThan(50);
  });

  it('renders a full page transposed (30 rows × 500 records) and moves across records', async () => {
    const page = makeWidePage(500, 30);
    const fixture = TestBed.createComponent(ResultsGridComponent);
    fixture.componentRef.setInput('columns', page.columns);
    fixture.componentRef.setInput('rows', page.rows);
    fixture.componentRef.setInput('keyColumns', ['id']);
    fixture.componentRef.setInput('editable', true);
    const element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();

    let start = performance.now();
    fixture.componentRef.setInput('transposed', true);
    await fixture.whenStable();
    const toggleMs = performance.now() - start;
    expect(element.querySelectorAll('tbody tr').length).toBe(30);
    expect(element.querySelectorAll('tbody td.cell').length).toBe(15_000);

    const moves = 50;
    start = performance.now();
    for (let i = 0; i < moves; i++) {
      const active = element.querySelector('tbody td.active')!;
      active.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
      await fixture.whenStable();
    }
    const moveMs = (performance.now() - start) / moves;
    expect(element.querySelector('tbody tr[data-row="0"] td[data-col="50"].active')).not.toBeNull();

    const active = element.querySelector('tbody td.active')!;
    start = performance.now();
    active.dispatchEvent(new KeyboardEvent('keydown', { key: 'Backspace', bubbles: true }));
    await fixture.whenStable();
    const editMs = performance.now() - start;
    expect(element.querySelectorAll('tbody td.edited').length).toBe(1);

    start = performance.now();
    active.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', metaKey: true, bubbles: true }));
    await fixture.whenStable();
    const selectAllMs = performance.now() - start;
    expect(element.querySelectorAll('tbody td[aria-selected="true"]').length).toBe(15_000);

    start = performance.now();
    fixture.componentRef.setInput('rows', makeWidePage(500, 30).rows);
    await fixture.whenStable();
    const newPageMs = performance.now() - start;

    console.info(
      `[grid benchmark, transposed] toggle ${toggleMs.toFixed(0)} ms, arrow move ${moveMs.toFixed(1)} ms, ` +
        `edit ${editMs.toFixed(1)} ms, select all ${selectAllMs.toFixed(0)} ms, ` +
        `next page ${newPageMs.toFixed(0)} ms`,
    );
    expect(toggleMs).toBeLessThan(5_000);
    expect(moveMs).toBeLessThan(50);
  });
});
