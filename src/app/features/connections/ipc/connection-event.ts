/** What the backend reports about a session's connection (Rust `live_session::ConnectionEvent`). */
export type ConnectionEvent =
  /** The connection was found lost; a new one is being opened. */
  | { kind: 'reconnecting'; sessionId: string }
  /** A new connection replaced the lost one. `transactionLost`: an open transaction was rolled back. */
  | { kind: 'reconnected'; sessionId: string; transactionLost: boolean }
  /** Opening the new connection failed; the next use or a manual reconnect tries again. */
  | { kind: 'reconnectFailed'; sessionId: string; message: string };
