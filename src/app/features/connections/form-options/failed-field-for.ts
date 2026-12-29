import { FailedField } from '@connections/models/connection-failure';
import { IpcError } from '@core/ipc/errors/ipc-error';

/** Which row of the connection sheet a failed test or save points at, so its message sits under that field. */
export function failedFieldFor(error: IpcError): FailedField {
  switch (error.kind) {
    case 'unreachable':
    case 'sshForwardRefused':
      return 'host';
    case 'authenticationFailed':
      return 'password';
    case 'accessDenied':
      return 'user';
    case 'databaseNotFound':
      return 'database';
    case 'tls':
      return 'tls';
    case 'clientCertificate':
      return 'clientCertificate';
    case 'sshUnreachable':
    case 'sshAuthFailed':
    case 'sshKey':
    case 'sshAgent':
    case 'sshHostKeyMismatch':
      return 'ssh';
    case 'sshUnknownHostKey':
      return 'hostKey';
    default:
      return 'form';
  }
}
