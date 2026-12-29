import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { LucideChevronDown, LucideChevronUp, LucideSearch, LucideX } from '@lucide/angular';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { columnMatches } from '@results/grid/column-finder/column-matches';
import { firstMatch } from '@results/grid/column-finder/first-match';
import { ColumnFind } from '@results/grid/column-finder/models/column-find';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

let nextId = 0;

/**
 * Finds a column of a wide result by name, like a browser's find bar: as the user types, the grid scrolls to the
 * first match and marks every other one. `↵` and `⇧↵` (or `↓` and `↑`) step through the matches, and `Esc` or
 * the close button goes to the current one, showing it if it was hidden. Leaving the bar closes it where the grid is.
 */
@Component({
  selector: 'app-column-finder',
  imports: [IconButtonComponent, LucideChevronDown, LucideChevronUp, LucideSearch, LucideX],
  templateUrl: './column-finder.component.html',
  styleUrl: './column-finder.component.css',
  host: { '(focusout)': 'onFocusOut($event)' },
})
export class ColumnFinderComponent {
  readonly columns = input.required<readonly ColumnMeta[]>();
  /** Per column, whether it is hidden. */
  readonly hidden = input<readonly boolean[]>([]);
  /** The matches and the current one, each time either changes, for the grid to mark and scroll to. */
  readonly found = output<ColumnFind>();
  /** The column to go to: the current match when the bar closes with `Esc` or its button. */
  readonly chosen = output<number>();
  /** Closed without a match: `escape` gives focus back to the grid, `blur` leaves it where it went. */
  readonly closed = output<'escape' | 'blur'>();

  private readonly statusId = `column-finder-status-${nextId++}`;
  private readonly query = signal('');
  private readonly matches = computed(() => columnMatches(this.columns(), this.query()));
  /** The current match, as an index into `matches`. */
  private readonly position = signal(0);
  private readonly current = computed(() => this.matches()[this.position()] ?? null);
  private readonly canStep = computed(() => this.matches().length > 1);
  private readonly status = computed(() => {
    const count = this.matches().length;
    if (this.query().trim() === '') {
      return '';
    }
    if (count === 0) {
      return 'No matches';
    }
    const current = this.current();
    const hidden = current !== null && this.hidden()[current] ? ' · Hidden' : '';
    return `${this.position() + 1} of ${count}${hidden}`;
  });
  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>('field');
  private readonly bar = viewChild.required<ElementRef<HTMLElement>>('bar');

  constructor() {
    afterNextRender(() => this.field().nativeElement.focus());
  }

  private onInput(value: string): void {
    this.query.set(value);
    this.position.set(firstMatch(this.columns(), this.matches(), value));
    this.emitFound();
  }

  private onKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      this.finish();
      return;
    }
    if (event.key === 'Enter' || event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const back = event.key === 'ArrowUp' || (event.key === 'Enter' && event.shiftKey);
      this.step(back ? -1 : 1);
    }
  }

  /** Moves to the next match (`1`) or the previous one (`-1`), wrapping around. */
  private step(delta: number): void {
    const count = this.matches().length;
    if (count === 0) {
      return;
    }
    this.position.update((position) => (position + delta + count) % count);
    this.emitFound();
  }

  private finish(): void {
    const current = this.current();
    if (current === null) {
      this.closed.emit('escape');
      return;
    }
    this.chosen.emit(current);
  }

  private emitFound(): void {
    this.found.emit({ matches: this.matches(), current: this.current() });
  }

  private keepFocus(event: MouseEvent): void {
    if (event.target !== this.field().nativeElement) {
      event.preventDefault();
    }
  }

  private onFocusOut(event: FocusEvent): void {
    const next = event.relatedTarget;
    if (next instanceof Node && this.bar().nativeElement.contains(next)) {
      return;
    }
    this.closed.emit('blur');
  }
}
