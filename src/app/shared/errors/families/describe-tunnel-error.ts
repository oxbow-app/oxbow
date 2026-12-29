import { ErrorDescription } from '@shared/errors/error-description';
import { TunnelError } from '@core/ipc/errors/tunnel-error';

/** The message for a `TunnelError`, one case per kind. */
export function describeTunnelError(error: TunnelError): ErrorDescription {
  switch (error.kind) {
    case 'sshUnreachable':
      return {
        title: 'Can’t reach the SSH server. Check its host and port, and your network.',
        detail: error.message,
      };
    case 'sshAuthFailed':
      return {
        title: 'The SSH server rejected the credentials. Check the SSH user, password or key.',
        detail: error.message,
      };
    case 'sshKey':
      return {
        title: 'Oxbow couldn’t use the SSH key. Check the key file and its passphrase.',
        detail: error.message,
      };
    case 'sshAgent':
      return {
        title: 'Oxbow couldn’t use ssh-agent. Start it and add your key with ssh-add.',
        detail: error.message,
      };
    case 'sshUnknownHostKey':
      return {
        title: `Oxbow doesn’t know the SSH server ${error.host}. Check its fingerprint before trusting it.`,
        detail: `${error.algorithm} ${error.fingerprint}`,
      };
    case 'sshHostKeyMismatch':
      return {
        title: `The SSH server ${error.host} presented a different key than the one recorded for it. It may be an impostor; if the server was reinstalled, update its entry in known_hosts.`,
        detail: `${error.algorithm} ${error.fingerprint}`,
      };
    case 'sshForwardRefused':
      return {
        title: `The SSH server couldn’t connect to ${error.host}:${error.port}. Check the database host and port as the SSH server sees them.`,
        detail: error.message,
      };
    case 'sshKnownHosts':
      return {
        title: 'Oxbow couldn’t save the trusted SSH host key. Check the disk and its permissions.',
        detail: error.message,
      };
  }
}
