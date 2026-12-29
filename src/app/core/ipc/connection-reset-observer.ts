import { IpcError } from '@core/ipc/errors/ipc-error';

type ConnectionResetObserver = (
  error: Extract<IpcError, { kind: 'connectionReset' }>,
  sessionId: string | null,
) => void;

const observers: ConnectionResetObserver[] = [];

/**
 * Calls `observer` for every `connectionReset` error any command rejects with, wherever it is shown, so the
 * connection state can flag a lost transaction. `sessionId` is the session the failed command ran on, or null when
 * its arguments carried none. Returns the function that stops observing.
 */
export function observeConnectionResets(observer: ConnectionResetObserver): () => void {
  observers.push(observer);
  return () => {
    const index = observers.indexOf(observer);
    if (index >= 0) {
      observers.splice(index, 1);
    }
  };
}

/** Called by `invokeCommand` with every error it is about to reject with. */
export function notifyConnectionReset(error: IpcError, sessionId: string | null = null): void {
  if (error.kind === 'connectionReset') {
    observers.forEach((observer) => observer(error, sessionId));
  }
}
