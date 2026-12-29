import { ConnectionConfig } from '@connections/ipc/connection-config';

/** A saved PostgreSQL connection for the server administration specs; `readOnly` as asked. */
export function adminTestConnection(readOnly = false): ConnectionConfig {
  return {
    id: 'c1',
    name: 'Local',
    engine: 'postgres',
    host: 'localhost',
    port: 54329,
    user: 'oxbow',
    database: 'oxbow',
    tls: 'prefer',
    caFile: null,
    clientCertificate: null,
    secretRef: null,
    ssh: null,
    queryTimeoutSeconds: null,
    readOnly,
  };
}
