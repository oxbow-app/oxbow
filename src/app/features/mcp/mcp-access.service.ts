import { DOCUMENT, Service, computed, inject, resource, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import {
  McpConnectionAccess,
  McpConnectionRow,
  McpHiddenObjects,
  McpQueryAccess,
  McpStatus,
} from '@mcp/ipc/mcp-status';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/**
 * The MCP server's status in this window and the changes to it: the server switch, what each connection shares,
 * its MCP user and what it hides. Settings and the main window's Agent panel both change it, each in its own
 * window, so the status is read again whenever the window gets focus.
 */
@Service()
export class McpAccessService {
  private readonly ipc = inject(McpIpcService);

  private readonly statusResource = resource({ loader: () => this.ipc.status() });
  /** `value()` throws while the resource is in error, so readers that show the error use `loadError`. */
  readonly status = computed(() =>
    this.statusResource.hasValue() ? this.statusResource.value() : undefined,
  );
  readonly enabled = computed(() => this.status()?.enabled ?? false);
  readonly connections = computed(() => this.status()?.connections ?? []);
  readonly loadError = computed<ErrorDescription | null>(() => {
    // `resource` wraps a rejection that is not an `Error` and keeps it as `cause`.
    const error = this.statusResource.error();
    return error ? describeIpcError(toIpcError(error.cause ?? error)) : null;
  });
  /** The last failed change; cleared by the next success. */
  readonly actionError = signal<ErrorDescription | null>(null);

  constructor() {
    // Setting the resource's value cancels a load in progress, and the status it loads has the clients anyway.
    const listening = this.ipc.onClients((clients) => {
      if (this.statusResource.isLoading() || !this.statusResource.hasValue()) {
        return;
      }
      this.statusResource.value.update((status) => status && { ...status, clients });
    });
    listenUntilDestroyed(inject(DOCUMENT).defaultView, 'focus', () => this.statusResource.reload());
    unlistenOnDestroy(listening);
  }

  /** The row of `connectionId`, once the status is loaded. */
  rowOf(connectionId: string): McpConnectionRow | undefined {
    return this.connections().find((row) => row.id === connectionId);
  }

  /** Read & Write on a connection that is not on this Mac waits for the user to confirm it. */
  needsWriteConfirmation(row: McpConnectionRow, queries: McpQueryAccess): boolean {
    return queries === 'readWrite' && !row.local;
  }

  /** Reads the status again, after a registration changed it. */
  reload(): void {
    this.actionError.set(null);
    this.statusResource.reload();
  }

  setEnabled(enabled: boolean): Promise<boolean> {
    return this.apply(() => this.ipc.setEnabled(enabled));
  }

  /**
   * The backend keeps the three in step: queries or proposals turn the schema on, and the schema off turns both
   * off (an agent cannot work on what it cannot see). The status it returns shows that.
   */
  setAccess(row: McpConnectionRow, access: McpConnectionAccess): Promise<boolean> {
    return this.apply(() => this.ipc.setConnectionAccess(row.id, access));
  }

  setUser(row: McpConnectionRow, user: string, password: string): Promise<boolean> {
    return this.apply(() => this.ipc.setConnectionUser(row.id, user, password));
  }

  createReadOnlyUser(row: McpConnectionRow, user: string): Promise<boolean> {
    return this.apply(() => this.ipc.createReadOnlyUser(row.id, user));
  }

  clearUser(row: McpConnectionRow): Promise<boolean> {
    return this.apply(() => this.ipc.clearConnectionUser(row.id));
  }

  /** Protecting a connection takes away Read & Write; the status it returns shows that. */
  setProtected(row: McpConnectionRow, isProtected: boolean): Promise<boolean> {
    return this.apply(() => this.ipc.setProtected(row.id, isProtected));
  }

  setHidden(row: McpConnectionRow, hidden: McpHiddenObjects): Promise<boolean> {
    return this.apply(() => this.ipc.setHidden(row.id, hidden));
  }

  /**
   * Runs a change and shows the status it returns; on failure the status stays and the error shows. Resolves with
   * whether the change went through.
   */
  private async apply(change: () => Promise<McpStatus>): Promise<boolean> {
    try {
      this.statusResource.value.set(await change());
      this.actionError.set(null);
      return true;
    } catch (error) {
      this.actionError.set(describeIpcError(toIpcError(error)));
      // The switch or popup already moved; reloading puts it back where the backend has it.
      this.statusResource.reload();
      return false;
    }
  }
}
