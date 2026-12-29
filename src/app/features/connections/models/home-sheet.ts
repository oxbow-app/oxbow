import { ConnectionConfig } from '@connections/ipc/connection-config';

/** Which sheet the start screen shows, if any. */
export type HomeSheet =
  { kind: 'none' } | { kind: 'delete'; connection: ConnectionConfig } | { kind: 'import' };
