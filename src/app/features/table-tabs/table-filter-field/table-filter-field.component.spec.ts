import { NO_ROW_COUNTS } from '@table-tabs/testing/no-row-counts';
import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { FilterHistoryService } from '@table-tabs/filter-history/filter-history.service';
import { TableSession } from '@table-tabs/table-session';
import { TableFilterFieldComponent } from './table-filter-field.component';

/** A run that never settles: the field only reads its status. */
const pendingRun = () =>
  new QueryRun(
    () => new Promise(() => undefined),
    () => Promise.resolve(),
  );

describe('TableFilterFieldComponent', () => {
  let views: (TableView | undefined)[];
  let session: TableSession;
  let element: HTMLElement;

  async function render(columns: ColumnMeta[] = []) {
    views = [];
    session = new TableSession(
      { schema: 'public', table: 'orders' },
      {
        ipc: {
          browseTable: (_sessionId, _schema, _table, options = {}) => {
            views.push(options.view);
            return pendingRun();
          },
        },
        edits: {
          applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
          previewEdits: () => Promise.resolve([]),
        },
        pageSize: () => 100,
        sessionId: () => 'session-1',
        updateTimeZone: () => undefined,
        rememberFilter: () => undefined,
        ...NO_ROW_COUNTS,
      },
    );
    if (columns.length > 0) {
      const run = pendingRun();
      vi.spyOn(run, 'columns').mockReturnValue(columns);
      vi.spyOn(session, 'run').mockReturnValue(run);
    }
    const fixture = TestBed.createComponent(TableFilterFieldComponent);
    fixture.componentRef.setInput('session', session);
    element = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
    return fixture;
  }

  const field = () => element.querySelector<HTMLInputElement>('input')!;
  const clearButton = () =>
    element.querySelector<HTMLButtonElement>('button[aria-label="Clear Filter"]');
  const labels = () =>
    [...element.querySelectorAll('[role="option"] .label')].map((label) => label.textContent);
  const listOpen = () => !element.querySelector<HTMLElement>('[role="listbox"]')!.hidden;

  /** Types `text` as the whole value, caret at the end, as the input event reports it. */
  async function type(text: string, fixture: Awaited<ReturnType<typeof render>>) {
    field().value = text;
    field().setSelectionRange(text.length, text.length);
    field().dispatchEvent(new Event('input', { bubbles: true }));
    await fixture.whenStable();
  }

  async function press(
    key: string,
    fixture: Awaited<ReturnType<typeof render>>,
    init: KeyboardEventInit = {},
  ) {
    field().dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }),
    );
    await fixture.whenStable();
  }

  it('is a plain text field with the condition placeholder, like the sidebar search', async () => {
    await render();

    expect(field().type).toBe('text');
    expect(field().placeholder).toBe('id > 100');
    expect(field().getAttribute('role')).toBe('combobox');
  });

  it('marks itself empty, so WHERE reads as part of the placeholder, only until something is typed', async () => {
    const fixture = await render();
    expect(element.classList).toContain('empty');

    await type('total', fixture);

    expect(element.classList).not.toContain('empty');
  });

  it('applies the typed condition on Return and shows that it is in use', async () => {
    const fixture = await render();

    await type('total > 20', fixture);
    expect(element.querySelector('kbd')).not.toBeNull();
    await press('Enter', fixture);

    expect(views).toEqual([{ sort: [], filter: 'total > 20' }]);
    expect(element.querySelector('kbd')).toBeNull();
    expect(element.classList).toContain('applied');
  });

  it('puts back the condition in use on Esc', async () => {
    const fixture = await render();
    session.filterBy('id = 1');
    await fixture.whenStable();

    await type('id = 2', fixture);
    await press('Escape', fixture);

    expect(field().value).toBe('id = 1');
    expect(views).toHaveLength(1);
  });

  it('clears the filter in use and reloads the whole table', async () => {
    const fixture = await render();
    session.filterBy('id = 1');
    await fixture.whenStable();

    clearButton()!.click();
    await fixture.whenStable();

    expect(views.at(-1)).toEqual({ sort: [], filter: null });
    expect(field().value).toBe('');
    expect(clearButton()).toBeNull();
  });

  describe('suggestions', () => {
    const columns: ColumnMeta[] = [
      { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
      { name: 'total', typeName: 'numeric', nullable: true, isPrimaryKey: false },
      { name: 'Order Date', typeName: 'date', nullable: true, isPrimaryKey: false },
    ];

    it('lists the columns and keywords that start with the word being typed', async () => {
      const fixture = await render(columns);

      await type('to', fixture);
      expect(labels()).toEqual(['total', 'to_char']);

      await type('total > 1 a', fixture);
      expect(labels()).toContain('AND');
      expect(field().getAttribute('aria-expanded')).toBe('true');
    });

    it('does not offer the previous table’s columns after moving to another table', async () => {
      const fixture = await render(columns);
      await type('to', fixture);
      expect(labels()).toContain('total');
      const other = new TableSession(
        { schema: 'public', table: 'customers' },
        {
          ipc: {
            browseTable: () => pendingRun(),
          },
          edits: {
            applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
            previewEdits: () => Promise.resolve([]),
          },
          pageSize: () => 100,
          sessionId: () => 'session-1',
          updateTimeZone: () => undefined,
          rememberFilter: () => undefined,
          ...NO_ROW_COUNTS,
        },
      );
      fixture.componentRef.setInput('session', other);
      await fixture.whenStable();

      await type('to', fixture);
      expect(labels()).not.toContain('total');
    });

    it('offers ILIKE for PostgreSQL', async () => {
      const fixture = await render(columns);

      await type('name il', fixture);

      expect(labels()).toContain('ILIKE');
    });

    it('accepts the highlighted suggestion on Return instead of applying, quoting a column that needs it', async () => {
      const fixture = await render(columns);

      await type('Ord', fixture);
      expect(labels()).toEqual(['Order Date']);
      await press('Enter', fixture);

      expect(field().value).toBe('"Order Date"');
      expect(listOpen()).toBe(false);
      expect(views).toEqual([]);

      await press('Enter', fixture);
      expect(views).toEqual([{ sort: [], filter: '"Order Date"' }]);
    });

    it('moves the highlight with the arrows and accepts with Tab', async () => {
      const fixture = await render(columns);

      await type('i', fixture);
      expect(labels().slice(0, 2)).toEqual(['id', 'IS NULL']);
      await press('ArrowDown', fixture);
      await press('Tab', fixture);

      expect(field().value).toBe('IS NULL');
    });

    it('closes the list on the first Esc and puts back the filter on the second', async () => {
      const fixture = await render(columns);
      session.filterBy('id = 1');
      await fixture.whenStable();

      await type('to', fixture);
      await press('Escape', fixture);
      expect(listOpen()).toBe(false);
      expect(field().value).toBe('to');

      await press('Escape', fixture);
      expect(field().value).toBe('id = 1');
    });

    it('opens on Ctrl-Space with nothing typed', async () => {
      const fixture = await render(columns);

      await press(' ', fixture, { ctrlKey: true });

      expect(labels().slice(0, 3)).toEqual(['id', 'total', 'Order Date']);
    });
  });

  describe('recent filters', () => {
    const recents = ['total > 20', "status = 'paid'", 'id < 5'];
    const groupLabels = () =>
      [...element.querySelectorAll('[role="presentation"].group')].map(
        (group) => group.textContent,
      );

    let forgotten: string[];

    function recentsAre(filters: readonly string[]) {
      forgotten = [];
      const stored = signal(filters);
      TestBed.configureTestingModule({
        providers: [
          {
            provide: FilterHistoryService,
            useValue: {
              recent: () => stored(),
              forget: (_table: unknown, filter: string) => {
                forgotten.push(filter);
                stored.update((list) => list.filter((other) => other !== filter));
              },
            },
          },
        ],
      });
    }

    it('lists them under a Recent label when the field gets focus empty', async () => {
      recentsAre(recents);
      const fixture = await render();

      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      expect(groupLabels()).toEqual(['Recent']);
      expect(labels()).toEqual(recents);
      expect(listOpen()).toBe(true);
    });

    it('offers no recent filters when there are none', async () => {
      recentsAre([]);
      const fixture = await render();

      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      expect(listOpen()).toBe(false);
    });

    it('applies the empty field on Return instead of taking the first recent filter', async () => {
      recentsAre(recents);
      const fixture = await render();
      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      await press('Enter', fixture);

      expect(field().value).toBe('');
      expect(views).toEqual([{ sort: [], filter: null }]);
    });

    it('fills the whole field with the one chosen with the arrows', async () => {
      recentsAre(recents);
      const fixture = await render();
      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      await press('ArrowDown', fixture);
      await press('ArrowDown', fixture);
      await press('Enter', fixture);

      expect(field().value).toBe("status = 'paid'");
      expect(listOpen()).toBe(false);
    });

    it('shows only the ones that match what is typed, after the word suggestions', async () => {
      recentsAre(recents);
      const fixture = await render([
        { name: 'total', typeName: 'numeric', nullable: true, isPrimaryKey: false },
      ]);

      await type('tot', fixture);

      expect(labels()).toEqual(['total', 'total > 20']);
      expect(groupLabels()).toEqual(['Recent']);
    });

    it('removes the highlighted one on Shift+Delete and keeps the list open', async () => {
      recentsAre(recents);
      const fixture = await render();
      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      await press('ArrowDown', fixture);
      await press('Delete', fixture, { shiftKey: true });

      expect(forgotten).toEqual(['total > 20']);
      expect(labels()).toEqual(["status = 'paid'", 'id < 5']);
      expect(listOpen()).toBe(true);
    });

    it('removes one with its button without filling the field', async () => {
      recentsAre(recents);
      const fixture = await render();
      field().dispatchEvent(new FocusEvent('focus'));
      await fixture.whenStable();

      element
        .querySelectorAll<HTMLButtonElement>('button[aria-label="Remove from Recent"]')[1]
        .click();
      await fixture.whenStable();

      expect(forgotten).toEqual(["status = 'paid'"]);
      expect(labels()).toEqual(['total > 20', 'id < 5']);
      expect(field().value).toBe('');
    });

    it('does not repeat the filter that is already typed', async () => {
      recentsAre(recents);
      const fixture = await render();

      await type('id < 5', fixture);

      expect(labels()).toEqual([]);
    });
  });
});
