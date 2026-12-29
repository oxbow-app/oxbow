import { ErrorDescription } from '@shared/errors/error-description';

/** A failed test or save, with the row its message goes under. */
export type ConnectionFailure = {
  field: FailedField;
  description: ErrorDescription;
};

/**
 * The form row an error is shown under; `database` means under the Database field, or the File field of a
 * database that is a file; `clientCertificate` means under the client key, `ssh` under the SSH
 * section, `form` above the buttons, and `hostKey` above the buttons too, with the fingerprint and a button to
 * trust the SSH server.
 */
export type FailedField =
  | 'host'
  | 'user'
  | 'password'
  | 'database'
  | 'tls'
  | 'clientCertificate'
  | 'ssh'
  | 'hostKey'
  | 'form';
