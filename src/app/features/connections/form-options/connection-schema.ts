import {
  applyWhen,
  max,
  min,
  required,
  schema,
  validate,
  validateTree,
} from '@angular/forms/signals';
import { ConnectionDraft } from '@connections/models/connection-draft';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

const PORT_RANGE = 'Enter a port from 1 to 65535.';
const TIMEOUT_RANGE = 'Enter a timeout from 1 to 86400 seconds, or leave it empty.';

/**
 * Validation for the connection sheet. Only Verify Certificate needs a CA file; with Verify Host it is optional. A
 * client certificate and its key go together while TLS is on.
 * The SSH fields are checked only while the tunnel is on (a stale value in a hidden field never blocks a save),
 * and the key file only for key authentication. A file-based engine needs its path, and none of the server's fields.
 */
export const connectionSchema = schema<ConnectionDraft>((path) => {
  required(path.name, { message: 'Enter a name for this connection.' });
  min(path.queryTimeout, 1, { message: TIMEOUT_RANGE });
  max(path.queryTimeout, 86400, { message: TIMEOUT_RANGE });
  // The backend takes whole seconds (u32): 1.5 would fail as a malformed command instead of here.
  validate(path.queryTimeout, ({ value }) =>
    value() === null || Number.isInteger(value())
      ? undefined
      : { kind: 'wholeSeconds', message: TIMEOUT_RANGE },
  );
  required(path.database, {
    when: ({ valueOf }) => ENGINE_TRAITS[valueOf(path.engine)].fileBased,
    message: 'Choose the database file.',
  });

  applyWhen(
    path,
    ({ valueOf }) => !ENGINE_TRAITS[valueOf(path.engine)].fileBased,
    (server) => {
      required(server.host, { message: 'Enter the server’s host name or IP address.' });
      required(server.port, { message: PORT_RANGE });
      min(server.port, 1, { message: PORT_RANGE });
      max(server.port, 65535, { message: PORT_RANGE });
      required(server.user, { message: 'Enter a user name.' });
      required(server.caFile, {
        when: ({ valueOf }) => valueOf(server.tls) === 'verifyCa',
        message: 'Enter the path of the CA file that signed the server’s certificate.',
      });
      // A certificate needs its key and a key its certificate: the error goes on the missing one.
      validateTree(server, ({ valueOf, fieldTreeOf }) => {
        if (valueOf(server.tls) === 'disable') {
          return undefined;
        }
        const hasCert = valueOf(server.clientCertFile).trim() !== '';
        const hasKey = valueOf(server.clientKeyFile).trim() !== '';
        if (hasCert === hasKey) {
          return undefined;
        }
        return hasCert
          ? {
              kind: 'missingClientKey',
              message: 'Enter the path of the client certificate’s private key.',
              fieldTree: fieldTreeOf(server.clientKeyFile),
            }
          : {
              kind: 'missingClientCert',
              message: 'Enter the path of the client certificate that goes with this key.',
              fieldTree: fieldTreeOf(server.clientCertFile),
            };
      });

      applyWhen(
        server,
        ({ valueOf }) => valueOf(server.ssh),
        (tunnel) => {
          required(tunnel.sshHost, { message: 'Enter the SSH server’s host name or IP address.' });
          required(tunnel.sshPort, { message: PORT_RANGE });
          min(tunnel.sshPort, 1, { message: PORT_RANGE });
          max(tunnel.sshPort, 65535, { message: PORT_RANGE });
          validate(tunnel.sshPort, ({ value }) =>
            value() === null || Number.isInteger(value())
              ? undefined
              : { kind: 'wholePort', message: PORT_RANGE },
          );
          required(tunnel.sshUser, { message: 'Enter the SSH user name.' });
          required(tunnel.sshKeyFile, {
            when: ({ valueOf }) => valueOf(tunnel.sshAuth) === 'privateKey',
            message: 'Enter the path of your private key file.',
          });
        },
      );
    },
  );
});
