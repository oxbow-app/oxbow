import { TransactionState } from './transaction-state';

const FLAGS = ['manualCommit', 'open', 'failed', 'schemaChangesCommit'] as const;

/** Whether a command's answer or an event's payload has the shape of a `TransactionState`. */
export function isTransactionState(payload: unknown): payload is TransactionState {
  if (typeof payload !== 'object' || payload === null) {
    return false;
  }
  const state = payload as Record<string, unknown>;
  return (
    typeof state['statements'] === 'number' &&
    FLAGS.every((flag) => typeof state[flag] === 'boolean')
  );
}
