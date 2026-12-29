import { ConnectionDraft } from '@connections/models/connection-draft';
import { DEFAULT_PORTS } from '@connections/draft/default-ports';
import { SSH_DEFAULT_PORT } from '@connections/draft/ssh-default-port';
import { ConnectionConfig } from '@connections/ipc/connection-config';

/** The form model for editing `config`, or for a new PostgreSQL connection on localhost when it is null. */
export function toDraft(config: ConnectionConfig | null): ConnectionDraft {
  if (config === null) {
    return {
      engine: 'postgres',
      name: '',
      host: 'localhost',
      port: DEFAULT_PORTS.postgres,
      user: '',
      password: '',
      database: '',
      tls: 'prefer',
      caFile: '',
      clientCertFile: '',
      clientKeyFile: '',
      ssh: false,
      sshHost: '',
      sshPort: SSH_DEFAULT_PORT,
      sshUser: '',
      sshAuth: 'password',
      sshKeyFile: '',
      sshSecret: '',
      queryTimeout: null,
      readOnly: false,
    };
  }
  const ssh = config.ssh;
  return {
    engine: config.engine,
    name: config.name,
    // A file has no server: going back to a server engine starts from the usual address.
    host: config.host === '' ? 'localhost' : config.host,
    port: config.port,
    user: config.user,
    password: '',
    database: config.database ?? '',
    tls: config.tls,
    caFile: config.caFile ?? '',
    clientCertFile: config.clientCertificate?.certFile ?? '',
    clientKeyFile: config.clientCertificate?.keyFile ?? '',
    ssh: ssh !== null,
    sshHost: ssh?.host ?? '',
    sshPort: ssh?.port ?? SSH_DEFAULT_PORT,
    sshUser: ssh?.user ?? '',
    sshAuth: ssh?.auth.method ?? 'password',
    sshKeyFile: ssh?.auth.method === 'privateKey' ? ssh.auth.keyFile : '',
    sshSecret: '',
    queryTimeout: config.queryTimeoutSeconds,
    readOnly: config.readOnly,
  };
}
