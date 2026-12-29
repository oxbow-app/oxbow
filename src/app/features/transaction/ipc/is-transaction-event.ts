import { isTransactionState } from './is-transaction-state';
import { TransactionEvent } from './transaction-state';

/** Whether a `session-transaction` payload has the shape of a `TransactionEvent`. */
export function isTransactionEvent(payload: unknown): payload is TransactionEvent {
  return (
    isTransactionState(payload) &&
    typeof (payload as Record<string, unknown>)['sessionId'] === 'string'
  );
}
