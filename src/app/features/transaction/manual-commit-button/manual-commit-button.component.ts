import { Component, computed, inject } from '@angular/core';
import { LucideGitCommitHorizontal } from '@lucide/angular';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TransactionService } from '@transaction/transaction.service';

/**
 * The Manual Commit toggle of the query toolbar. It switches the window's session, not only the tab: every tab
 * runs on the same connection, so they share the transaction. Hidden on a read-only connection.
 */
@Component({
  selector: 'app-manual-commit-button',
  imports: [IconButtonComponent, LucideGitCommitHorizontal],
  template: `
    @if (transactions.available()) {
      <button
        oxIconButton
        label="Manual Commit"
        [pressed]="manual()"
        [disabled]="transactions.busy()"
        (click)="transactions.toggleManualCommit()"
      >
        <svg lucideGitCommitHorizontal aria-hidden="true"></svg>
      </button>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
  `,
})
export class ManualCommitButtonComponent {
  private readonly transactions = inject(TransactionService);

  private readonly manual = computed(() => this.transactions.state().manualCommit);
}
