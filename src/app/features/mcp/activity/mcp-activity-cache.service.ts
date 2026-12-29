import { Injectable, inject, signal } from '@angular/core';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';

/**
 * The last calls read for each activity filter (`''` for every connection), for the window's lifetime: a list
 * opened again shows them at once while it reads the log again.
 */
@Injectable({ providedIn: 'root' })
export class McpActivityCacheService {
  private readonly ipc = inject(McpIpcService);
  private readonly lastRead = new Map<string, readonly McpActivityEntry[]>();
  /** Every connection's calls, once `prefetch` has read them. */
  readonly prefetched = signal<readonly McpActivityEntry[] | null>(null);

  /**
   * Reads every connection's calls ahead of time, so Activity opens on them. A failure is left for the list to
   * meet and report when it reads the log itself.
   */
  prefetch(): void {
    if (this.lastRead.has('')) {
      return;
    }
    this.ipc.activity().then(
      (entries) => {
        if (!this.lastRead.has('')) {
          this.lastRead.set('', entries);
        }
        this.prefetched.set(entries);
      },
      () => undefined,
    );
  }

  get(filter: string): readonly McpActivityEntry[] | undefined {
    return this.lastRead.get(filter);
  }

  set(filter: string, entries: readonly McpActivityEntry[]): void {
    this.lastRead.set(filter, entries);
  }
}
