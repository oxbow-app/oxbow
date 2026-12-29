import { Provider, inject } from '@angular/core';
import { CONNECTION_OPENER } from '@connections/connection-opener.token';
import { ConnectionOpener } from '@connections/models/connection-opener';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { SessionStateService } from '@session/session-state.service';

/** Lets the connection list open connections through the window's session. */
export function provideConnectionOpener(): Provider {
  return {
    provide: CONNECTION_OPENER,
    useFactory: (): ConnectionOpener => {
      const sessionState = inject(SessionStateService);
      const lastConnection = inject(LastConnectionService);
      return {
        connectingId: sessionState.connectingId,
        connect: (connection) => sessionState.connect(connection),
        takeStartupFailure: () => lastConnection.takeStartupFailure(),
      };
    },
  };
}
