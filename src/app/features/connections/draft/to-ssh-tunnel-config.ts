import { ConnectionDraft } from '@connections/models/connection-draft';
import { SSH_DEFAULT_PORT } from '@connections/draft/ssh-default-port';
import { SshAuth, SshTunnelConfig } from '@connections/ipc/connection-config';

/**
 * The tunnel to save or test from a valid draft, or null when the tunnel is off. Text is trimmed; `secretRef`
 * is the backend's, so it is always sent as null.
 */
export function toSshTunnelConfig(draft: ConnectionDraft): SshTunnelConfig | null {
  if (!draft.ssh) {
    return null;
  }
  return {
    host: draft.sshHost.trim(),
    port: draft.sshPort ?? SSH_DEFAULT_PORT,
    user: draft.sshUser.trim(),
    auth: toSshAuth(draft),
    secretRef: null,
  };
}

function toSshAuth(draft: ConnectionDraft): SshAuth {
  switch (draft.sshAuth) {
    case 'password':
      return { method: 'password' };
    case 'privateKey':
      return { method: 'privateKey', keyFile: draft.sshKeyFile.trim() };
    case 'agent':
      return { method: 'agent' };
  }
}
