import { Signal } from '@angular/core';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { StartupFailure } from '@connections/models/startup-failure';

/** What the connection list needs to open a connection; the session feature provides it. */
export type ConnectionOpener = {
  /** The connection being opened, while it opens. */
  readonly connectingId: Signal<string | null>;
  /** Opens the connection and shows its workspace; rejects with the `IpcError` when it cannot. */
  connect(connection: ConnectionConfig): Promise<void>;
  /** Why the connection of last time could not be reopened at startup, once; null otherwise. */
  takeStartupFailure(): StartupFailure | null;
};
