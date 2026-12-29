import { ErrorDescription } from '@shared/errors/error-description';
import { DriverError } from '@core/ipc/errors/driver-error';
import { UNREACHABLE_TITLES } from '@shared/errors/unreachable-titles';

/** The message for a `DriverError`, one case per kind. */
export function describeDriverError(error: DriverError): ErrorDescription {
  switch (error.kind) {
    case 'unsupportedEngine':
      return {
        title: 'This version of Oxbow can’t connect to this kind of database.',
        detail: null,
      };
    case 'unreachable':
      return { title: UNREACHABLE_TITLES[error.reason], detail: error.message };
    case 'authenticationFailed':
      return { title: 'The server rejected the user name or password.', detail: error.message };
    case 'accessDenied':
      return {
        title: 'The server doesn’t let this user connect from here, or to this database.',
        detail: error.message,
      };
    case 'unsupportedAuthentication':
      return {
        title: 'The server asks for a sign-in method Oxbow doesn’t support.',
        detail: error.message,
      };
    case 'databaseNotFound':
      return {
        title: 'That database doesn’t exist. Check how it’s spelled.',
        detail: error.message,
      };
    case 'tls':
      return {
        title: 'The secure connection failed. Check the TLS mode and the CA file.',
        detail: error.message,
      };
    case 'clientCertificate':
      return {
        title: 'The client certificate couldn’t be used. Check the certificate and key files.',
        detail: error.message,
      };
    case 'query':
      return { title: 'The server couldn’t run the statement.', detail: error.message };
    case 'cancelled':
      return { title: 'The statement was cancelled.', detail: null };
    case 'timedOut':
      return {
        title: `Query timed out after ${error.seconds} s.`,
        detail: 'Raise the query timeout in the connection’s settings, or narrow the query.',
      };
    case 'connectionLost':
      return {
        title: 'The connection to the server was lost. Connect again to continue.',
        detail: error.message,
      };
    case 'sinkClosed':
      return {
        title: 'The result was closed before all rows arrived. Run the statement again.',
        detail: null,
      };
  }
}
