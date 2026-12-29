import { toIpcError } from '@core/ipc/errors/to-ipc-error';

describe('toIpcError', () => {
  it('keeps an error with a known kind', () => {
    const error = { kind: 'sessionNotFound', sessionId: 'session-1' };

    expect(toIpcError(error)).toBe(error);
  });

  it('wraps a string as a transport error', () => {
    expect(toIpcError('invalid args')).toEqual({ kind: 'transport', message: 'invalid args' });
  });

  it('wraps an object with an unknown kind as a transport error', () => {
    expect(toIpcError({ kind: 'surprise' })).toEqual({
      kind: 'transport',
      message: '{"kind":"surprise"}',
    });
  });

  it('does not take inherited properties for kinds', () => {
    expect(toIpcError({ kind: 'toString' }).kind).toBe('transport');
  });

  it('wraps anything else as a transport error', () => {
    expect(toIpcError(undefined)).toEqual({ kind: 'transport', message: 'undefined' });
  });
});
