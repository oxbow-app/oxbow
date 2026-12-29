import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ConnectionConfig } from './connection-config';
import { ConnectionLayout } from './connection-layout';

/** Saved connections. Every method rejects with an `IpcError`. */
@Service()
export class ConnectionsIpcService {
  list(): Promise<ConnectionConfig[]> {
    return invokeCommand('list_connections');
  }

  /**
   * Saves `config`. With a `password` or `sshSecret` (the SSH password or key passphrase) it is stored in the
   * Keychain, and an empty one deletes the saved one; without one, a saved secret is kept.
   */
  save(config: ConnectionConfig, password?: string, sshSecret?: string): Promise<void> {
    return invokeCommand('save_connection', {
      config,
      password: password ?? null,
      sshSecret: sshSecret ?? null,
    });
  }

  /** The saved password of connection `id` (read from the Keychain), or null when it has none. */
  password(id: string): Promise<string | null> {
    return invokeCommand('connection_password', { id });
  }

  /** The saved SSH password or key passphrase of connection `id`, or null when it has none. */
  sshSecret(id: string): Promise<string | null> {
    return invokeCommand('connection_ssh_secret', { id });
  }

  /**
   * Saves a copy of connection `id` as `copyId` named `name`, with copies of its password and SSH secret, and
   * returns it. Rejects with `connectionNotFound` when there is no connection `id`.
   */
  duplicate(id: string, copyId: string, name: string): Promise<ConnectionConfig> {
    return invokeCommand('duplicate_connection', { id, copyId, name });
  }

  /** Creates an empty database file at `path`. A file already there is left as it is. */
  createDatabaseFile(path: string): Promise<void> {
    return invokeCommand('create_database_file', { path });
  }

  /** How the connection list is arranged: its top-level order and its groups. */
  layout(): Promise<ConnectionLayout> {
    return invokeCommand('connection_layout');
  }

  /** Replaces the arrangement of the connection list: its order, its groups and their folding and members. */
  saveLayout(layout: ConnectionLayout): Promise<void> {
    return invokeCommand('save_connection_layout', { layout });
  }

  /** Deletes the connection and its secrets, and closes its open sessions. */
  delete(id: string): Promise<void> {
    return invokeCommand('delete_connection', { id });
  }

  /**
   * Connects with `config`, through its SSH tunnel if it has one, and disconnects. Without a `password` or
   * `sshSecret`, a saved connection with the same id uses its saved one.
   */
  test(config: ConnectionConfig, password?: string, sshSecret?: string): Promise<void> {
    return invokeCommand('test_connection', {
      config,
      password: password ?? null,
      sshSecret: sshSecret ?? null,
    });
  }

  /**
   * Trusts `publicKey` (from an `sshUnknownHostKey` error) as the host key of the SSH server `host:port`. It is
   * recorded in Oxbow's own known hosts file, never in `~/.ssh/known_hosts`.
   */
  trustHostKey(host: string, port: number, publicKey: string): Promise<void> {
    return invokeCommand('trust_ssh_host_key', { host, port, publicKey });
  }
}
