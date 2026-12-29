import { Component, computed, inject } from '@angular/core';
import { ExportSelectionsService } from '@export/export-selections.service';
import { ActiveResultService } from '@result-status/active-result.service';
import { selectionSummaryFor } from '@result-status/selection-summary/selection-summary-for';

const SUMMARY_HINT = 'Over the selected rows of this page. NULLs are not counted.';

/**
 * The status bar's figures for the active grid's selection, when it spans more than one cell: "Count · Sum ·
 * Avg · Min · Max" when every selected value is a number, only Count otherwise. Over the page's loaded
 * rows as they came from the database; NULLs are not counted.
 *
 * It takes only the room the rest of the bar leaves: when that runs short, the figures drop from the end (Max
 * first, Count never) while the connection name beside them stays whole. Each figure is a flex item that wraps
 * to a second, clipped line instead of being cut in half. The tooltip always lists every figure.
 */
@Component({
  selector: 'app-selection-summary',
  template: `
    @if (summary(); as summary) {
      <span class="summary" [title]="hint()">
        <span class="figure">Count {{ summary.count }}</span>
        @if (summary.numbers; as numbers) {
          <span class="figure">Sum {{ numbers.sum }}</span>
          <span class="figure">Avg {{ numbers.avg }}</span>
          <span class="figure">Min {{ numbers.min }}</span>
          <span class="figure">Max {{ numbers.max }}</span>
        }
      </span>
    }
  `,
  styles: `
    /* Sized from the room left over (a zero basis that grows ahead of the results side, up to every figure on
       one line), so the bar only has to shrink the connection name once the summary is down to its widest
       figure. Shrinking it instead would shorten the name too: any shrink is shared out among every item. */
    :host {
      display: flex;
      flex: 10000 0 0;
      align-self: stretch;
      min-inline-size: min-content;
      max-inline-size: max-content;
    }

    /* With no figures it leaves the bar, or the bar's gap on each side of it would push the export button away
       from the items before it. */
    :host:not(:has(.summary)) {
      display: none;
    }

    /* One visible line: a figure that does not fit wraps below it, where the overflow hides it whole. */
    .summary {
      display: flex;
      flex-wrap: wrap;
      align-content: flex-start;
      column-gap: var(--space-1);
      min-inline-size: 0;
      overflow: hidden;
      white-space: nowrap;
      font-variant-numeric: tabular-nums;
      user-select: text;
    }

    .figure {
      display: flex;
      align-items: center;
      gap: var(--space-1);
      block-size: 100%;
    }

    .figure + .figure::before {
      content: '·' / '';
    }
  `,
})
export class SelectionSummaryComponent {
  private readonly active = inject(ActiveResultService).state;
  private readonly selections = inject(ExportSelectionsService);

  private readonly summary = computed(() => {
    const run = this.active()?.run;
    if (run === undefined || run.status() !== 'succeeded') {
      return null;
    }
    return selectionSummaryFor(run.rows(), this.selections.of(run));
  });

  private readonly hint = computed(() => {
    const summary = this.summary();
    if (summary === null) {
      return '';
    }
    const numbers = summary.numbers;
    const figures =
      numbers === null
        ? `Count ${summary.count}`
        : `Count ${summary.count} · Sum ${numbers.sum} · Avg ${numbers.avg} · Min ${numbers.min} · Max ${numbers.max}`;
    return `${figures}\n${SUMMARY_HINT}`;
  });
}
