/**
 * Checks the transaction wire type against the JSON the Rust side produces (`src-tauri/src/commands/fixtures.rs`).
 * The expected value is a typed literal, so the compiler checks it against the TypeScript type and `toEqual`
 * against the Rust output.
 */
import transactionEventFixture from '@core/ipc/testing/fixtures/transaction-event.json';
import { isTransactionEvent } from './is-transaction-event';
import { TransactionEvent } from './transaction-state';

describe('transaction wire types match the Rust fixtures', () => {
  it('TransactionEvent', () => {
    const open = {
      manualCommit: true,
      open: true,
      failed: false,
      statements: 3,
      schemaChangesCommit: true,
    };
    const expected: TransactionEvent[] = [
      { sessionId: 'session-1', ...open },
      {
        sessionId: 'session-1',
        manualCommit: false,
        open: false,
        failed: false,
        statements: 0,
        schemaChangesCommit: false,
      },
      { sessionId: 'session-2', ...open, failed: true },
    ];

    expect(transactionEventFixture).toEqual(expected);
    expect(transactionEventFixture.every(isTransactionEvent)).toBe(true);
  });

  it('rejects payloads of another shape', () => {
    expect(isTransactionEvent(null)).toBe(false);
    expect(isTransactionEvent({ sessionId: 'session-1', open: true })).toBe(false);
    expect(isTransactionEvent({ kind: 'reconnecting', sessionId: 'session-1' })).toBe(false);
  });
});
