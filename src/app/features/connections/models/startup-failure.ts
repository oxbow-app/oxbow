import { ConnectionConfig } from '@connections/ipc/connection-config';
import { IpcError } from '@core/ipc/errors/ipc-error';

/** The connection of last time that could not be opened at startup, and why. */
export type StartupFailure = { connection: ConnectionConfig; error: IpcError };
