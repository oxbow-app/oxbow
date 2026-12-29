/** The state of a session's connection (Rust `live_session::ConnectionStatus`). */
export type ConnectionStatus = 'connected' | 'reconnecting' | 'lost';
