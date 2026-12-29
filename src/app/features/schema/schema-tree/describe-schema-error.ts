import { IpcError } from '@core/ipc/errors/ipc-error';

/** What failed and what to do about it, in a line the user can act on. */
export function describeSchemaError(error: IpcError | undefined): string {
  switch (error?.kind) {
    case 'unreachable':
    case 'connectionLost':
      return 'The connection to the database was lost. Check that the server is running, then try again.';
    case 'authenticationFailed':
    case 'accessDenied':
      return 'The database refused the saved credentials. Edit the connection and try again.';
    case 'databaseNotFound':
      return 'The database no longer exists. Edit the connection and try again.';
    case 'sessionNotFound':
      return 'This session is no longer open. Reconnect to browse its tables.';
    default:
      return 'Something went wrong while reading the database structure. Try again.';
  }
}
