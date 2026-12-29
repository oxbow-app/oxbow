import { isConnectionEvent } from './is-connection-event';

describe('isConnectionEvent', () => {
  it('accepts the three events the backend sends', () => {
    expect(isConnectionEvent({ kind: 'reconnecting', sessionId: 's' })).toBe(true);
    expect(isConnectionEvent({ kind: 'reconnected', sessionId: 's', transactionLost: false })).toBe(
      true,
    );
    expect(isConnectionEvent({ kind: 'reconnectFailed', sessionId: 's', message: 'm' })).toBe(true);
  });

  it('rejects anything else', () => {
    expect(isConnectionEvent(null)).toBe(false);
    expect(isConnectionEvent({ kind: 'reconnecting' })).toBe(false);
    expect(isConnectionEvent({ kind: 'reconnected', sessionId: 's' })).toBe(false);
    expect(isConnectionEvent({ kind: 'other', sessionId: 's' })).toBe(false);
  });
});
