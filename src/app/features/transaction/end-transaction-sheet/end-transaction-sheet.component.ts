import { Component, computed, inject } from '@angular/core';
import { ButtonComponent } from '@shared/button/button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TransactionService } from '@transaction/transaction.service';

/**
 * Asks how to end the open transaction before the window leaves the connection (Disconnect, another connection or
 * database, Quit): Commit, Roll Back, or Cancel to stay. `Esc` stays.
 */
@Component({
  selector: 'app-end-transaction-sheet',
  imports: [ButtonComponent, SheetComponent],
  templateUrl: './end-transaction-sheet.component.html',
  styleUrl: './end-transaction-sheet.component.css',
})
export class EndTransactionSheetComponent {
  private readonly transactions = inject(TransactionService);

  private readonly failed = computed(() => this.transactions.state().failed);
  private readonly heading = computed(() =>
    this.failed() ? 'Roll back the failed transaction?' : 'Commit the open transaction?',
  );
  private readonly message = computed(() => {
    const { failed, statements } = this.transactions.state();
    if (failed) {
      return 'A statement failed in it, so its changes can only be rolled back.';
    }
    const count = statements === 1 ? '1 statement hasn’t' : `${statements} statements haven’t`;
    return `${count} been committed. Leaving without committing rolls them back.`;
  });
}
