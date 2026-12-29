import { computed, inject, resource } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { McpActivityCacheService } from '@mcp/activity/mcp-activity-cache.service';
import { McpActivityFeed } from '@mcp/models/mcp-activity-feed';
import { toMcpActivityItem } from '@mcp/activity/to-mcp-activity-item';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/** The most entries the list keeps as live ones arrive. */
const MAX_ENTRIES = 200;

/**
 * The tool calls of the connection `connectionId()` returns (of every connection while it returns null), newest
 * first: read from the log, then kept live as calls end. `engines` gives each connection's engine, to highlight
 * its SQL. Call it in an injection context.
 */
export function injectMcpActivityFeed(
  connectionId: () => string | null,
  engines: () => ReadonlyMap<string, EngineKind>,
): McpActivityFeed {
  const ipc = inject(McpIpcService);
  const lastRead = inject(McpActivityCacheService);
  const entries = resource({
    params: () => ({ connectionId: connectionId() }),
    loader: ({ params }) => ipc.activity(params.connectionId ?? undefined),
  });

  // One id per entry for as long as it is listed, so a new entry at the top (or the oldest dropping off the cap)
  // does not change the others' keys and rebuild their rows.
  const ids = new WeakMap<McpActivityEntry, number>();
  let nextId = 0;
  const idOf = (entry: McpActivityEntry): number => {
    let id = ids.get(entry);
    if (id === undefined) {
      id = nextId++;
      ids.set(entry, id);
    }
    return id;
  };

  // While the log loads, the list shows what it read last time for this filter, or keeps the calls it shows, so it
  // does not flash empty.
  const filterKey = (): string => connectionId() ?? '';
  let shown: readonly McpActivityEntry[] = [];
  const items = computed(() => {
    const now = new Date();
    const key = filterKey();
    if (entries.hasValue()) {
      shown = entries.value();
      lastRead.set(key, shown);
    } else if (entries.error()) {
      shown = [];
    } else {
      shown = lastRead.get(key) ?? shown;
    }
    return shown.map((entry) => toMcpActivityItem(entry, idOf(entry), engines(), now));
  });
  const loaded = computed(
    () =>
      entries.hasValue() ||
      entries.error() !== undefined ||
      lastRead.get(filterKey()) !== undefined,
  );

  const listening = ipc.onActivity((entry) => {
    const filter = connectionId();
    if (filter !== null && entry.connectionId !== filter) {
      return;
    }
    // Setting the resource's value cancels a load in progress. Rust writes the entry to the log before it
    // sends it, so the load brings it unless it read the log in the same instant.
    if (entries.isLoading() || !entries.hasValue()) {
      return;
    }
    entries.value.update((list) => [entry, ...(list ?? [])].slice(0, MAX_ENTRIES));
  });
  unlistenOnDestroy(listening);

  return { items, loaded, clear: () => entries.value.set([]) };
}
