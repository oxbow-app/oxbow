import { ConnectionEvent } from './connection-event';

/** Whether a `session-connection` payload has the shape of a `ConnectionEvent`. */
export function isConnectionEvent(payload: unknown): payload is ConnectionEvent {
  if (typeof payload !== 'object' || payload === null) {
    return false;
  }
  const event = payload as Record<string, unknown>;
  if (typeof event['sessionId'] !== 'string') {
    return false;
  }
  switch (event['kind']) {
    case 'reconnecting':
      return true;
    case 'reconnected':
      return typeof event['transactionLost'] === 'boolean';
    case 'reconnectFailed':
      return typeof event['message'] === 'string';
    default:
      return false;
  }
}
