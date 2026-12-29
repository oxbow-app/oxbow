import { ConnectionDraft } from '@connections/models/connection-draft';
import { DEFAULT_PORTS } from '@connections/draft/default-ports';
import { isVerifyMode } from '@connections/draft/is-verify-mode';
import { toClientCertificate } from '@connections/draft/to-client-certificate';
import { toSshTunnelConfig } from '@connections/draft/to-ssh-tunnel-config';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

/**
 * The config to save or test from a valid draft. Text is trimmed, empty optionals become null, the CA file
 * is dropped for modes that do not verify and the client certificate when TLS is off, and the SSH tunnel is
 * sent only when it is on. `secretRef` is the backend's, so it is always sent as null. A file has no server, so
 * none of the server's fields are sent. Read Only applies to every engine.
 */
export function toConnectionConfig(draft: ConnectionDraft, id: string): ConnectionConfig {
  const caFile = draft.caFile.trim();
  const database = draft.database.trim();
  if (ENGINE_TRAITS[draft.engine].fileBased) {
    return {
      id,
      name: draft.name.trim(),
      engine: draft.engine,
      host: '',
      port: 0,
      user: '',
      database: database === '' ? null : database,
      tls: 'disable',
      caFile: null,
      clientCertificate: null,
      secretRef: null,
      ssh: null,
      queryTimeoutSeconds: draft.queryTimeout,
      readOnly: draft.readOnly,
    };
  }
  return {
    id,
    name: draft.name.trim(),
    engine: draft.engine,
    host: draft.host.trim(),
    port: draft.port ?? DEFAULT_PORTS[draft.engine],
    user: draft.user.trim(),
    database: database === '' ? null : database,
    tls: draft.tls,
    caFile: isVerifyMode(draft.tls) && caFile !== '' ? caFile : null,
    clientCertificate: toClientCertificate(draft),
    secretRef: null,
    ssh: toSshTunnelConfig(draft),
    queryTimeoutSeconds: draft.queryTimeout,
    readOnly: draft.readOnly,
  };
}
