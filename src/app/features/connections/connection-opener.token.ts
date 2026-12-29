import { InjectionToken } from '@angular/core';
import { ConnectionOpener } from '@connections/models/connection-opener';

/** Opens connections for the connection list, without the list depending on the session feature. */
export const CONNECTION_OPENER = new InjectionToken<ConnectionOpener>('CONNECTION_OPENER');
