import { Service, computed, inject, resource } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConnectionsIpcService } from '@connections/ipc/connections-ipc.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';

/**
 * The saved connections, as a resource that loads them from the backend. Saving or deleting through the store
 * reloads the list in place; `retry()` does the same after a failed load.
 */
@Service()
export class ConnectionsStoreService {
  private readonly ipc = inject(ConnectionsIpcService);
  readonly connections = resource({
    loader: () => this.ipc.list(),
  });
  /**
   * Secrets already read from the Keychain, by connection id, so going back to a connection fills its fields at
   * once instead of reading again (an empty field, then the dots). Only this app's own saves change them, and
   * those forget them; a failed read is not kept.
   */
  private readonly passwords = new Map<string, Promise<string | null>>();
  private readonly sshSecrets = new Map<string, Promise<string | null>>();

  /** Why the last load failed. `resource` wraps a rejection that is not an `Error` and keeps it as `cause`. */
  readonly loadError = computed<IpcError | null>(() => {
    const error = this.connections.error();
    if (error === undefined) {
      return null;
    }
    return toIpcError(error.cause ?? error);
  });

  /**
   * Saves `config`; a missing `password` or `sshSecret` keeps the saved one and an empty one deletes it. Rejects
   * with an `IpcError`.
   */
  async save(config: ConnectionConfig, password?: string, sshSecret?: string): Promise<void> {
    await this.ipc.save(config, password, sshSecret);
    this.forgetSecrets(config.id);
    this.bump();
  }

  /**
   * Saves a copy of the connection with a new id, named `<name> copy` like Finder, and its secrets copied in
   * the Keychain; returns it. Rejects with an `IpcError`.
   */
  async duplicate(connection: ConnectionConfig): Promise<ConnectionConfig> {
    const copy = await this.ipc.duplicate(
      connection.id,
      crypto.randomUUID(),
      `${connection.name} copy`,
    );
    this.bump();
    return copy;
  }

  /** Deletes the connection, its Keychain password and its sessions. Rejects with an `IpcError`. */
  async delete(id: string): Promise<void> {
    await this.ipc.delete(id);
    this.forgetSecrets(id);
    this.bump();
  }

  /**
   * Connects with `config` (through its SSH tunnel, if any) and disconnects. Without a `password` or
   * `sshSecret`, an existing connection uses its saved one. Rejects with an `IpcError`.
   */
  test(config: ConnectionConfig, password?: string, sshSecret?: string): Promise<void> {
    return this.ipc.test(config, password, sshSecret);
  }

  /** The saved password of connection `id`, or null when it has none. Rejects with an `IpcError`. */
  password(id: string): Promise<string | null> {
    return this.readOnce(this.passwords, id, () => this.ipc.password(id));
  }

  /** The saved SSH password or key passphrase of connection `id`, or null. Rejects with an `IpcError`. */
  sshSecret(id: string): Promise<string | null> {
    return this.readOnce(this.sshSecrets, id, () => this.ipc.sshSecret(id));
  }

  /** Trusts an SSH server's host key after the user checked its fingerprint. Rejects with an `IpcError`. */
  trustHostKey(host: string, port: number, publicKey: string): Promise<void> {
    return this.ipc.trustHostKey(host, port, publicKey);
  }

  /** Loads the list again after connections were saved elsewhere (an import). */
  refresh(): void {
    // An import may have replaced the secrets of connections it overwrote.
    this.passwords.clear();
    this.sshSecrets.clear();
    this.bump();
  }

  retry(): void {
    this.bump();
  }

  /**
   * Loads the list again keeping the current one meanwhile (`reload`, not new params): the screen never drops to
   * "Loading Connections…" between a save or delete and the new list, which flashed.
   */
  private bump(): void {
    this.connections.reload();
  }

  /** The read kept in `cache` for `id`, or a new one, shared by everyone who asks while it is pending. */
  private readOnce(
    cache: Map<string, Promise<string | null>>,
    id: string,
    read: () => Promise<string | null>,
  ): Promise<string | null> {
    const kept = cache.get(id);
    if (kept) {
      return kept;
    }
    const reading = read();
    cache.set(id, reading);
    reading.catch(() => cache.delete(id));
    return reading;
  }

  private forgetSecrets(id: string): void {
    this.passwords.delete(id);
    this.sshSecrets.delete(id);
  }
}
