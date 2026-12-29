import { Component, computed, inject } from '@angular/core';
import { LucideGitCommitHorizontal, LucideTriangleAlert } from '@lucide/angular';
import { ButtonComponent } from '@shared/button/button.component';
import { TransactionService } from '@transaction/transaction.service';
import { EndTransactionSheetComponent } from '@transaction/end-transaction-sheet/end-transaction-sheet.component';

/**
 * The strip above the status bar while the window's session has a transaction open: how many statements wait in
 * it, with Commit and Roll Back. A transaction a failed statement aborted offers only Roll Back. It also shows the
 * question that leaving the connection asks while the transaction is open.
 */
@Component({
  selector: 'app-transaction-bar',
  imports: [
    ButtonComponent,
    EndTransactionSheetComponent,
    LucideGitCommitHorizontal,
    LucideTriangleAlert,
  ],
  templateUrl: './transaction-bar.component.html',
  styleUrl: './transaction-bar.component.css',
})
export class TransactionBarComponent {
  private readonly transactions = inject(TransactionService);

  private readonly state = this.transactions.state;
  private readonly summary = computed(() => {
    const { failed, statements, schemaChangesCommit } = this.state();
    if (failed) {
      return 'Transaction failed · A statement failed in it, so it can only be rolled back.';
    }
    const count = `${statements} ${statements === 1 ? 'statement' : 'statements'}`;
    const note = schemaChangesCommit ? ' · A schema change commits it on its own.' : '';
    return `Transaction open · ${count}${note}`;
  });
}
