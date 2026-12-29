import {
  Component,
  ElementRef,
  computed,
  inject,
  input,
  linkedSignal,
  signal,
  viewChild,
} from '@angular/core';
import { LucideCircleX, LucideFunnel, LucideX } from '@lucide/angular';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import {
  ConditionSuggestion,
  ConditionSuggestions,
  acceptSuggestion,
  conditionSuggestions,
} from '@editor/completion/condition-suggestions';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SessionStateService } from '@session/session-state.service';
import { FilterHistoryService } from '@table-tabs/filter-history/filter-history.service';
import { TableSession } from '@table-tabs/table-session';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';

let nextId = 0;

/**
 * The table tab's `WHERE` field: an SQL condition typed in a plain text field, like the sidebar's search, with a
 * list of suggestions (the table's columns, keywords, functions) under it while a word is typed. Return applies
 * the condition (or the highlighted suggestion while the list is open), Esc closes the list and then puts back
 * the condition in use, and the clear button removes it. A recent filter leaves the list with its × button or
 * Shift+Delete while highlighted. The backend checks the condition and the server runs
 * it; an error shows where the rows would be, with a Clear Filter button.
 */
@Component({
  selector: 'app-table-filter-field',
  imports: [ShortcutKeysComponent, IconButtonComponent, LucideCircleX, LucideFunnel, LucideX],
  templateUrl: './table-filter-field.component.html',
  styleUrl: './table-filter-field.component.css',
  host: {
    '[class.applied]': 'applied() !== null',
    '[class.empty]': "draft() === '' && applied() === null",
    '[class.failed]': 'failed()',
    '[class.disabled]': 'session().locked()',
  },
})
export class TableFilterFieldComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly history = inject(FilterHistoryService);

  readonly session = input.required<TableSession>();

  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? 'postgres');
  /**
   * The columns the condition can use: the ones of the page shown. A failed run has none, so the last known
   * ones are kept; the user is probably fixing the condition that made it fail. Only the same table's: the
   * toolbar keeps this field when the user moves to another table tab.
   */
  private readonly columns = linkedSignal<
    { session: TableSession; columns: readonly ColumnMeta[] },
    readonly ColumnMeta[]
  >({
    source: () => ({ session: this.session(), columns: this.session().run()?.columns() ?? [] }),
    computation: ({ session, columns }, previous) =>
      columns.length > 0 || previous === undefined || previous.source.session !== session
        ? columns
        : previous.value,
  });

  /** The text being typed; follows the session when its filter changes. */
  private readonly draft = linkedSignal(() => this.session().filter() ?? '');
  private readonly applied = computed(() => this.session().filter());
  /** The typed text differs from the condition in use, so Return would change the rows. */
  private readonly pending = computed(() => this.draft().trim() !== (this.applied() ?? ''));
  private readonly failed = computed(
    () => this.applied() !== null && this.session().run()?.status() === 'failed',
  );
  private readonly hint = computed(() =>
    this.session().locked()
      ? 'Save or discard the changes to filter'
      : 'An SQL condition, as after WHERE. Return applies it, Esc puts back the one in use.',
  );

  /** The filters recently run on this table, most recent first. */
  private readonly recentFilters = computed(() => this.history.recent(this.session().table));

  /** The open list of suggestions, or null when it is closed. */
  private readonly suggestions = signal<ConditionSuggestions | null>(null);
  /** The highlighted suggestion; -1 when none is, so Return still applies an empty field. */
  private readonly activeIndex = signal(0);
  /** The open list with its Recent heading placed before the first recent filter. */
  private readonly listItems = computed(() => {
    const items = this.suggestions()?.items ?? [];
    return items.map((item, index) => ({
      item,
      index,
      startsRecent: item.kind === 'recent' && items[index - 1]?.kind !== 'recent',
    }));
  });

  private readonly anchor = `--table-filter-${nextId}`;
  private readonly listId = `table-filter-suggestions-${nextId++}`;

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>('field');

  /** Puts the caret in the field; the list then offers the recent filters when nothing is typed. */
  focus(): void {
    this.field().nativeElement.focus();
  }

  private optionId(index: number): string {
    return `${this.listId}-${index}`;
  }

  private onInput(field: HTMLInputElement): void {
    this.draft.set(field.value);
    this.suggest(field, false);
  }

  private onKeydown(event: KeyboardEvent, field: HTMLInputElement): void {
    const open = this.suggestions();
    if (event.key === ' ' && event.ctrlKey) {
      event.preventDefault();
      this.suggest(field, true);
      return;
    }
    if (open !== null && event.key === 'Delete' && event.shiftKey) {
      const item = open.items[this.activeIndex()];
      if (item?.kind === 'recent') {
        event.preventDefault();
        this.forget(item.insert, field);
      }
      return;
    }
    if (open !== null) {
      switch (event.key) {
        case 'ArrowDown':
        case 'ArrowUp': {
          event.preventDefault();
          this.moveActive(event.key === 'ArrowDown' ? 1 : -1, open.items.length);
          return;
        }
        case 'Enter':
        case 'Tab':
          if (this.activeIndex() < 0) {
            break;
          }
          event.preventDefault();
          this.accept(this.activeIndex(), field);
          return;
        case 'Escape':
          event.preventDefault();
          this.close();
          return;
      }
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      this.session().filterBy(this.draft());
    } else if (event.key === 'Escape') {
      event.preventDefault();
      this.draft.set(this.applied() ?? '');
    }
  }

  private accept(index: number, field: HTMLInputElement): void {
    const open = this.suggestions();
    const item = open?.items[index];
    if (open === null || item === undefined) {
      return;
    }
    const next =
      item.kind === 'recent'
        ? { text: item.insert, caret: item.caret }
        : acceptSuggestion(this.draft(), open, item);
    this.draft.set(next.text);
    field.value = next.text;
    field.setSelectionRange(next.caret, next.caret);
    this.close();
  }

  /** Removes a recent filter and shows the list again without it, the highlight staying in place. */
  private forget(filter: string, field: HTMLInputElement): void {
    const active = this.activeIndex();
    this.history.forget(this.session().table, filter);
    this.suggest(field, false);
    const count = this.suggestions()?.items.length ?? 0;
    if (active >= 0 && count > 0) {
      this.activeIndex.set(Math.min(active, count - 1));
    }
  }

  private close(): void {
    this.suggestions.set(null);
  }

  /** Removes the condition in use, or just the typed text when none is applied. */
  private clear(): void {
    this.draft.set('');
    this.close();
    if (this.applied() !== null) {
      this.session().filterBy(null);
    }
    this.focus();
  }

  private moveActive(step: number, count: number): void {
    this.activeIndex.update((index) => {
      if (index < 0) {
        return step > 0 ? 0 : count - 1;
      }
      return (index + step + count) % count;
    });
  }

  private onFocus(field: HTMLInputElement): void {
    if (field.value.trim() === '') {
      this.suggest(field, false);
    }
  }

  /** The words that complete what is typed, then the recent filters that contain it (all of them when empty). */
  private suggest(field: HTMLInputElement, explicit: boolean): void {
    const caret = field.selectionStart ?? field.value.length;
    const words = conditionSuggestions(this.engine(), this.columns(), field.value, caret, explicit);
    const items = [...(words?.items ?? []), ...this.matchingRecents(field.value)];
    if (items.length === 0) {
      this.suggestions.set(null);
      return;
    }
    this.suggestions.set({ from: words?.from ?? caret, to: words?.to ?? caret, items });
    this.activeIndex.set(field.value.trim() === '' ? -1 : 0);
  }

  private matchingRecents(text: string): ConditionSuggestion[] {
    const typed = text.trim().toLowerCase();
    return this.recentFilters()
      .filter((filter) => filter.toLowerCase().includes(typed) && filter.toLowerCase() !== typed)
      .map((filter) => ({ label: filter, kind: 'recent', insert: filter, caret: filter.length }));
  }
}
