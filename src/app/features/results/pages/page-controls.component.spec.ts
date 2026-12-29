import { ComponentFixture, TestBed } from '@angular/core/testing';
import { PageControlsComponent } from '@results/pages/page-controls.component';
import { FakePagedRun } from '@results/testing/fake-paged-run';

describe('PageControlsComponent', () => {
  let fixture: ComponentFixture<PageControlsComponent>;
  let element: HTMLElement;
  let run: FakePagedRun;

  beforeEach(async () => {
    run = new FakePagedRun();
    fixture = TestBed.createComponent(PageControlsComponent);
    fixture.componentRef.setInput('run', run);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const button = (label: string) =>
    element.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
  const range = () => element.querySelector('.range')!.textContent!.trim();
  const select = () => element.querySelector('select')!;

  it('shows the range and the total', () => {
    expect(range()).toBe('1–100 of 1,234');
  });

  it('shows only the range while the total is unknown', async () => {
    run.bufferedState.set(null);
    await fixture.whenStable();
    expect(range()).toBe('1–100');
  });

  it('shows the total of a browse once its last page is reached', async () => {
    run.bufferedState.set(null);
    run.offsetState.set(200);
    run.rowsOnPage.set(37);
    run.hasMore.set(false);
    await fixture.whenStable();
    expect(range()).toBe('201–237 of 237');
  });

  it('says when there are no rows', async () => {
    run.rowsOnPage.set(0);
    run.bufferedState.set(null);
    run.hasMore.set(false);
    await fixture.whenStable();
    expect(range()).toBe('0 of 0');
    run.hasMore.set(true);
    await fixture.whenStable();
    expect(range()).toBe('No rows');
  });

  it('says it is loading until the first rows arrive', async () => {
    run.rowsOnPage.set(0);
    run.statusState.set('running');
    await fixture.whenStable();
    expect(range()).toBe('Loading…');
  });

  it('disables first and previous on the first page', () => {
    expect(button('First Page').disabled).toBe(true);
    expect(button('Previous Page').disabled).toBe(true);
    expect(button('Next Page').disabled).toBe(false);
    expect(button('Last Page').disabled).toBe(false);
  });

  it('navigates with the buttons', async () => {
    button('Next Page').click();
    button('Last Page').click();
    run.offsetState.set(500);
    await fixture.whenStable();
    button('Previous Page').click();
    button('First Page').click();
    expect(run.calls).toEqual(['next', 'goTo:12', 'previous', 'goTo:0']);
  });

  it('disables next and last on the last page, and last while the page count is unknown', async () => {
    run.offsetState.set(1200);
    run.rowsOnPage.set(34);
    await fixture.whenStable();
    expect(button('Next Page').disabled).toBe(true);
    expect(button('Last Page').disabled).toBe(true);

    run.bufferedState.set(null);
    run.offsetState.set(0);
    await fixture.whenStable();
    expect(button('Next Page').disabled).toBe(false);
    expect(button('Last Page').disabled).toBe(true);
  });

  it('offers the page sizes and changes the page size', async () => {
    expect([...select().options].map((option) => option.textContent)).toEqual([
      '25 rows',
      '50 rows',
      '100 rows',
      '250 rows',
      '500 rows',
    ]);
    expect(select().value).toBe('100');
    select().value = '250';
    select().dispatchEvent(new Event('change'));
    expect(run.calls).toEqual(['size:250']);
  });

  it('shows a spinner and marks itself busy while a page loads', async () => {
    expect(element.querySelector('.spinner')).toBeNull();
    run.loadingState.set(true);
    await fixture.whenStable();
    expect(element.querySelector('.spinner')).not.toBeNull();
    expect(element.getAttribute('aria-busy')).toBe('true');
    expect(element.querySelector('.range')!.classList).toContain('loading');
  });

  it('hints that the result was truncated', async () => {
    expect(element.querySelector('.hint')).toBeNull();
    run.truncatedState.set(true);
    run.bufferedState.set(10000);
    await fixture.whenStable();
    expect(element.querySelector('.hint')!.textContent!.trim()).toBe('Truncated at 10,000 rows');
  });

  it('says a sort covers only the loaded rows of a result paused at the cap', async () => {
    run.truncatedState.set(true);
    run.canFetchMoreState.set(true);
    run.bufferedState.set(10000);
    await fixture.whenStable();
    expect(element.querySelector('.partial-sort')).toBeNull();

    run.sortState.set([{ column: 'id', direction: 'asc' }]);
    await fixture.whenStable();

    const note = element.querySelector<HTMLElement>('.partial-sort')!;
    expect(note.textContent!.trim()).toBe('Only loaded rows are sorted');
    expect(note.title).toBe(
      'The sort covers the 10,000 rows loaded so far. Fetch More or Fetch All sorts the new rows in with them.',
    );
    run.truncatedState.set(false);
    await fixture.whenStable();
    expect(element.querySelector('.partial-sort')).toBeNull();
  });

  it('offers to fetch more rows while the statement is paused at the cap', async () => {
    run.truncatedState.set(true);
    run.canFetchMoreState.set(true);
    run.bufferedState.set(10000);
    await fixture.whenStable();
    const action = (label: string) =>
      [...element.querySelectorAll<HTMLButtonElement>('button')].find(
        (candidate) => candidate.textContent!.trim() === label,
      )!;

    expect(action('Fetch More').title).toBe('Fetch the next 10,000 rows');
    action('Fetch More').click();
    action('Fetch All').click();

    expect(run.calls).toEqual(['fetchMore:10000', 'fetchMore:all']);
    expect(element.textContent).not.toContain('Truncated');
  });

  it('says the statement stopped at the memory limit and still offers to fetch', async () => {
    run.truncatedState.set(true);
    run.canFetchMoreState.set(true);
    run.atMemoryLimitState.set(true);
    run.bufferedState.set(2500000);
    await fixture.whenStable();

    const hint = element.querySelector<HTMLElement>('.hint')!;
    expect(hint.textContent!.trim()).toBe('Stopped at the memory limit');
    expect(hint.title).toBe(
      'Stopped at the memory limit (1 GB of rows across open results). Close other results, or use Run Again to File to export every row.',
    );
    expect(element.textContent).toContain('Fetch All');
  });

  it('counts the rows while a fetch reads and stops it on request', async () => {
    run.canFetchMoreState.set(true);
    run.fetchingMoreState.set(true);
    run.bufferedState.set(14000);
    await fixture.whenStable();

    expect(element.textContent).toContain('Fetching… 14,000 rows');
    [...element.querySelectorAll<HTMLButtonElement>('button')]
      .find((candidate) => candidate.textContent!.trim() === 'Stop')!
      .click();

    expect(run.calls).toEqual(['cancel']);
  });

  it('says when a page failed to load', async () => {
    run.pageErrorState.set({ kind: 'transport', message: 'boom' });
    await fixture.whenStable();
    expect(element.querySelector('.error')!.textContent).toContain('Couldn’t load the page');
  });

  it('disables everything until the run succeeded', async () => {
    run.statusState.set('running');
    await fixture.whenStable();
    expect(button('Next Page').disabled).toBe(true);
    expect(select().disabled).toBe(true);
  });

  it('holds the page while locked', async () => {
    fixture.componentRef.setInput('locked', true);
    await fixture.whenStable();
    expect(button('Next Page').disabled).toBe(true);
    expect(button('Next Page').title).toBe('Save or discard your changes first.');
    expect(select().disabled).toBe(true);
  });
});

describe('PageControlsComponent with numbered pages', () => {
  let fixture: ComponentFixture<PageControlsComponent>;
  let element: HTMLElement;
  let run: FakePagedRun;

  beforeEach(async () => {
    // A table browse on its third page: nothing buffered, more rows after this page.
    run = new FakePagedRun();
    run.bufferedState.set(null);
    run.offsetState.set(200);
    fixture = TestBed.createComponent(PageControlsComponent);
    fixture.componentRef.setInput('run', run);
    fixture.componentRef.setInput('numbered', true);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
  });

  const button = (label: string) =>
    element.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
  const field = () => element.querySelector<HTMLInputElement>('input[type="number"]')!;
  const fieldText = () =>
    element.querySelector('app-page-number-field')!.textContent!.replace(/\s+/g, ' ').trim();
  const typePage = async (page: string) => {
    field().value = page;
    field().dispatchEvent(new Event('input'));
    element.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await fixture.whenStable();
  };

  it('shows the page number without a count until the rows are counted', async () => {
    expect(field().value).toBe('3');
    expect(fieldText()).toBe('Page');
    expect(button('Last Page').disabled).toBe(true);

    fixture.componentRef.setInput('totalRows', 12001);
    await fixture.whenStable();

    expect(element.querySelector('.count')!.textContent!.trim()).toBe('of 121');
    expect(button('Last Page').disabled).toBe(false);
  });

  it('labels the page field', () => {
    const label = element.querySelector<HTMLLabelElement>('label')!;

    expect(label.textContent!.trim()).toBe('Page');
    expect(label.htmlFor).toBe(field().id);
  });

  it('goes to the last page once the rows are counted', async () => {
    fixture.componentRef.setInput('totalRows', 12001);
    await fixture.whenStable();

    button('Last Page').click();

    expect(run.calls).toEqual(['goTo:120 of 12001']);
  });

  it('goes to a typed page', async () => {
    await typePage('42');

    expect(run.calls).toEqual(['goTo:41']);
  });

  it('refuses a page past the counted ones and says why', async () => {
    fixture.componentRef.setInput('totalRows', 1000);
    await fixture.whenStable();

    await typePage('11');

    expect(run.calls).toEqual([]);
    expect(element.querySelector('[role="alert"]')!.textContent).toContain('There are 10 pages.');
  });

  it('puts the current page back on Escape', async () => {
    field().value = '9';
    field().dispatchEvent(new Event('input'));
    field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await fixture.whenStable();

    expect(field().value).toBe('3');
  });

  it('disables the page field while locked', async () => {
    fixture.componentRef.setInput('locked', true);
    await fixture.whenStable();

    expect(field().disabled).toBe(true);
  });
});
