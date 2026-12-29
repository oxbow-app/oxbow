import { SshAuth, TlsMode } from '@connections/ipc/connection-config';
import { EngineKind } from '@core/ipc/common/engine-kind';

/**
 * The connection sheet's form model. Optional text fields are empty strings here and null in
 * `ConnectionConfig`; `password` and `sshSecret` never leave the sheet except to `save` and `test`.
 *
 * The SSH fields are flat and kept while the tunnel is off, so turning it off and on again loses nothing;
 * `toConnectionConfig` sends them only when `ssh` is on. `sshSecret` is the SSH password or the key's passphrase,
 * depending on `sshAuth`.
 */
export type ConnectionDraft = {
  engine: EngineKind;
  name: string;
  host: string;
  port: number | null;
  user: string;
  password: string;
  database: string;
  tls: TlsMode;
  caFile: string;
  /** The client certificate and its key: both or neither, and only sent while TLS is on. */
  clientCertFile: string;
  clientKeyFile: string;
  ssh: boolean;
  sshHost: string;
  sshPort: number | null;
  sshUser: string;
  sshAuth: SshAuth['method'];
  sshKeyFile: string;
  sshSecret: string;
  /** Seconds; empty means no limit. */
  queryTimeout: number | null;
  readOnly: boolean;
};
