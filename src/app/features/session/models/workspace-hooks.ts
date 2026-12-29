import { ConnectionConfig } from '@connections/ipc/connection-config';

/** Why the workspace opened: a new connection, or a switch to another database of the same one. */
export type ConnectReason = 'connect' | 'switch';

/** Work to do when the workspace shows a connection that is still opening (reopening its tabs at startup). */
export type OpeningHook = (connection: ConnectionConfig) => Promise<void>;

/** Work to do right after a connection opens. */
export type ConnectedHook = (connection: ConnectionConfig, reason: ConnectReason) => Promise<void>;

/** Work to finish before a connection is left. */
export type LeavingHook = () => Promise<void>;

/** Work to do once a session is gone (forgetting what was kept for it), with its id. */
export type SessionClosedHook = (sessionId: string) => void;

/** Asks the user before a connection is left (an open transaction); resolves whether the window may leave. */
export type LeaveCheck = () => Promise<boolean>;
