import { Component, computed, input } from '@angular/core';
import {
  LucideChevronFirst,
  LucideChevronLast,
  LucideChevronLeft,
  LucideChevronRight,
  LucideChevronsUpDown,
  LucideLoaderCircle,
} from '@lucide/angular';
import { PAGE_SIZE_OPTIONS } from '@shared/preferences/page-size-options';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { PagedRun } from '@results/pages/models/paged-run';
import { FetchMoreComponent } from '@results/pages/fetch-more/fetch-more.component';
import { pageCountFor } from '@results/pages/page-count-for';
import { PageNumberFieldComponent } from '@results/pages/page-number-field/page-number-field.component';

const NUMBER = new Intl.NumberFormat('en-US');

/**
 * Pagination for a `QueryRun`: first, previous, the row range ("1–100 of 1,234", or "1–100"
 * while the total is unknown) or, when `numbered`, the page number field ("Page 3 of 120"), next, last, and
 * the rows-per-page popup. Shows a spinner while a page loads and Fetch More when the result reached the
 * backend's cap. Meant for the status bar.
 */
@Component({
  selector: 'app-page-controls',
  imports: [
    LucideChevronFirst,
    LucideChevronLast,
    LucideChevronLeft,
    LucideChevronRight,
    LucideChevronsUpDown,
    LucideLoaderCircle,
    PopupButtonComponent,
    FetchMoreComponent,
    PageNumberFieldComponent,
  ],
  templateUrl: './page-controls.component.html',
  styleUrl: './page-controls.component.css',
  host: {
    role: 'group',
    'aria-label': 'Pages',
    '[attr.aria-busy]': 'run().loadingPage()',
  },
})
export class PageControlsComponent {
  readonly run = input.required<PagedRun>();
  /**
   * Holds the current page: navigation and the page size are disabled. Bind it to the grid's pending changes,
   * since moving to another page drops them.
   */
  readonly locked = input(false);
  /**
   * Rows in the whole result when the caller knows them and the run does not (a table tab's row count): it
   * gives the page count, so Last works before the last page was seen.
   */
  readonly totalRows = input<number | null>(null);
  /** Shows "Page [3] of 120", a field to type a page into, instead of the row range. */
  readonly numbered = input(false);

  private readonly sizes = PAGE_SIZE_OPTIONS;
  private readonly ready = computed(() => this.run().status() === 'succeeded' && !this.locked());
  private readonly lockHint = computed(() =>
    this.locked() ? 'Save or discard your changes first.' : null,
  );
  /** Pages in the whole result, once known: from `totalRows`, else from the run. */
  private readonly pageCount = computed(() => {
    const totalRows = this.totalRows();
    const run = this.run();
    return totalRows === null ? run.pageCount() : pageCountFor(totalRows, run.pageSize());
  });
  /** Rows in the whole result, once known: `totalRows`, the buffered count, or the end of a browse's last page. */
  private readonly total = computed(() => {
    const totalRows = this.totalRows();
    if (totalRows !== null) {
      return totalRows;
    }
    const run = this.run();
    if (run.pageCount() === null) {
      return null;
    }
    return run.rowsBuffered() ?? run.rangeEnd();
  });
  private readonly rangeLabel = computed(() => {
    const run = this.run();
    const total = this.total();
    if (run.rangeStart() === 0) {
      if (run.status() === 'running') {
        return 'Loading…';
      }
      return total === null ? 'No rows' : `0 of ${NUMBER.format(total)}`;
    }
    const range = `${NUMBER.format(run.rangeStart())}–${NUMBER.format(run.rangeEnd())}`;
    return total === null ? range : `${range} of ${NUMBER.format(total)}`;
  });
  private readonly canGoBack = computed(() => this.ready() && this.run().hasPrevious());
  private readonly canGoForward = computed(() => this.ready() && this.run().hasNext());
  private readonly canGoLast = computed(() => {
    const count = this.pageCount();
    return this.canGoForward() && count !== null && this.run().pageIndex() < count - 1;
  });

  private first(): void {
    this.run().goToPage(0);
  }

  private goTo(index: number): void {
    this.run().goToPage(index, this.totalRows() ?? undefined);
  }

  private previous(): void {
    this.run().previousPage();
  }

  private next(): void {
    this.run().nextPage();
  }

  private last(): void {
    const count = this.pageCount();
    if (count !== null) {
      this.run().goToPage(count - 1, this.totalRows() ?? undefined);
    }
  }

  private changeSize(event: Event): void {
    this.run().setPageSize(Number((event.target as HTMLSelectElement).value));
  }
}
