import { Service } from '@angular/core';
import { listen } from '@tauri-apps/api/event';
import { invokeCommand } from '@core/ipc/invoke-command';
import { isTransactionEvent } from './is-transaction-event';
import { TransactionEvent, TransactionState } from './transaction-state';

/** The event Rust emits (`sessions::commands::SESSION_TRANSACTION_EVENT`) when a session's transaction changes. */
const SESSION_TRANSACTION_EVENT = 'session-transaction';

/** Manual commit mode and the open transaction of a session. Promises reject with an `IpcError`. */
@Service()
export class TransactionIpcService {
  /** Calls `handler` for every transaction event of any session until the returned function is called. */
  onEvent(handler: (event: TransactionEvent) => void): Promise<() => void> {
    return listen<unknown>(SESSION_TRANSACTION_EVENT, (event) => {
      if (isTransactionEvent(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /** The session's state now, for a window that missed the events. */
  state(sessionId: string): Promise<TransactionState> {
    return invokeCommand('transaction_state', { sessionId });
  }

  /** Turns manual commit mode on or off; an open transaction stays open. */
  setManualCommit(sessionId: string, manual: boolean): Promise<TransactionState> {
    return invokeCommand('set_manual_commit', { sessionId, manual });
  }

  /** Whether manual commit mode opens the transaction before plain reads too. */
  setBeginOnReads(sessionId: string, beginOnReads: boolean): Promise<void> {
    return invokeCommand('set_begin_on_reads', { sessionId, beginOnReads });
  }

  /** Commits the open transaction. One where a statement failed is refused (`transactionRefused`). */
  commit(sessionId: string): Promise<TransactionState> {
    return invokeCommand('commit_transaction', { sessionId });
  }

  rollback(sessionId: string): Promise<TransactionState> {
    return invokeCommand('rollback_transaction', { sessionId });
  }
}
