import { TransactionRefusal } from '@core/ipc/errors/transaction-refusal';

/** What each refusal because of the open transaction tells the user; nothing was sent to the server. */
export const TRANSACTION_REFUSALS: Readonly<Record<TransactionRefusal, string>> = {
  implicitCommit:
    'This server commits the open transaction before a schema change. Commit or roll back first, or run it again.',
  transactionOpen:
    'A transaction is open, and this commits on its own. Commit or roll back the transaction first.',
  transactionFailed: 'A statement failed in the open transaction, so it can only be rolled back.',
};
