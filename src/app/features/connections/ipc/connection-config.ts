import { EngineKind } from '@core/ipc/common/engine-kind';

/**
 * A saved connection (Rust `domain::ConnectionConfig`). It never holds the password: that travels
 * separately to `saveConnection` and lives in the Keychain. `secretRef` is set by the backend and ignored
 * when sent.
 */
export type ConnectionConfig = {
  id: string;
  name: string;
  engine: EngineKind;
  host: string;
  port: number;
  user: string;
  database: string | null;
  tls: TlsMode;
  /** PEM file with the CA for the verify modes. */
  caFile: string | null;
  /** The certificate and key presented when the server asks for one; null for none. */
  clientCertificate: ClientCertificate | null;
  secretRef: string | null;
  /** The SSH server to tunnel through, or null to reach the database directly. */
  ssh: SshTunnelConfig | null;
  /** Seconds a statement run from the editor or a script may take before the server stops it; null for no limit. */
  queryTimeoutSeconds: number | null;
  /**
   * Sessions open in the engine's read-only mode, statements that change data or the schema are refused, and the
   * grid, the diagram and Import Data do not edit.
   */
  readOnly: boolean;
};

/**
 * How Oxbow proves who it is to the SSH server (Rust `domain::SshAuth`). The password, or the key's passphrase,
 * travels separately and lives in the Keychain; ssh-agent needs neither.
 */
export type SshAuth =
  { method: 'password' } | { method: 'privateKey'; keyFile: string } | { method: 'agent' };

/**
 * The SSH server a connection tunnels through (Rust `domain::SshTunnelConfig`). The connection's own host and
 * port are the database as the SSH server sees it. `secretRef` is set by the backend and ignored when sent.
 */
export type SshTunnelConfig = {
  host: string;
  port: number;
  user: string;
  auth: SshAuth;
  secretRef: string | null;
};

/**
 * A TLS client certificate (Rust `domain::ClientCertificate`): a PEM certificate, with its chain after it, and
 * its unencrypted PEM key. Paths only; the key stays in its file.
 */
export type ClientCertificate = {
  certFile: string;
  keyFile: string;
};

/** How a connection negotiates TLS; libpq's `sslmode` (Rust `domain::TlsMode`). */
export type TlsMode = 'disable' | 'prefer' | 'require' | 'verifyCa' | 'verifyFull';
