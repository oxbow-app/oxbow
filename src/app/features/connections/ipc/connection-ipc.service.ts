import { Service } from '@angular/core';
import { listen } from '@tauri-apps/api/event';
import { isConnectionEvent } from './is-connection-event';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ConnectionEvent } from './connection-event';
import { ConnectionStatus } from './connection-status';

/** The event Rust emits (`commands::sessions::SESSION_CONNECTION_EVENT`) when a session's connection changes. */
const SESSION_CONNECTION_EVENT = 'session-connection';

/** Connection health of open sessions: lost, reconnecting and reconnected. Promises reject with an `IpcError`. */
@Service()
export class ConnectionIpcService {
  /** Calls `handler` for every connection event of any session until the returned function is called. */
  onEvent(handler: (event: ConnectionEvent) => void): Promise<() => void> {
    return listen<unknown>(SESSION_CONNECTION_EVENT, (event) => {
      if (isConnectionEvent(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /** The session's connection state now, for a window that missed the events. */
  status(sessionId: string): Promise<ConnectionStatus> {
    return invokeCommand('session_connection_status', { sessionId });
  }

  /** The Reconnect button: checks the connection and replaces it if lost; resolves with the status afterwards. */
  reconnect(sessionId: string): Promise<ConnectionStatus> {
    return invokeCommand('reconnect_session', { sessionId });
  }
}
