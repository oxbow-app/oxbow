import { ConnectionConfig } from '@connections/ipc/connection-config';

/** The connection the window works on and the backend session opened for it. */
export type ActiveSession = {
  connection: ConnectionConfig;
  sessionId: string;
};
