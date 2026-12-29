import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  linkedSignal,
  signal,
  viewChild,
} from '@angular/core';
import { LucideDatabase, LucideList, LucidePlug, LucideSettings } from '@lucide/angular';
import { AppIpcService } from '@core/ipc/app/app-ipc.service';
import { SettingsPane } from '@core/ipc/app/settings-pane';
import { GeneralSettingsComponent } from '@settings/general-settings/general-settings.component';
import { McpAccessService } from '@mcp/mcp-access.service';
import { McpActivityCacheService } from '@mcp/activity/mcp-activity-cache.service';
import { SqlFormatCacheService } from '@mcp/activity/sql-format-cache.service';
import { AgentsPage, McpSettingsComponent } from '@mcp/mcp-settings/mcp-settings.component';
import { toSharingLevel } from '@mcp/sharing/to-sharing-level';
import { PLATFORM } from '@shared/platform/platform.token';
import { WindowControlsComponent } from '@shared/window-chrome/window-controls/window-controls.component';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/** A page of the Settings window: General, or one of the Agents pages. */
type SettingsPage = 'general' | AgentsPage;

/** A connection in the sidebar: its name beside its access in a few words. */
type SidebarConnection = {
  readonly id: string;
  readonly name: string;
  readonly level: string;
};

/** A pane the main window asked for; a new object each time, so asking again for the same one still opens it. */
type PaneRequest = { readonly pane: SettingsPane };

/**
 * The Settings window, laid out like System Settings: a sidebar under the traffic lights (on Windows and Linux,
 * beside a strip with only a close button) with General, then the Agents pages (Apps, Activity and every saved
 * connection with what it shares), and the page picked there beside it. It opens on General, or on Agents when
 * its address asks for it (`?pane=mcp`), and switches when the main window asks for a pane.
 */
@Component({
  selector: 'app-settings-window',
  imports: [
    GeneralSettingsComponent,
    McpSettingsComponent,
    WindowControlsComponent,
    LucideDatabase,
    LucideList,
    LucidePlug,
    LucideSettings,
  ],
  // One instance for the window: the sidebar and the Agents pages read the same status.
  providers: [McpAccessService],
  templateUrl: './settings-window.component.html',
  styleUrl: './settings-window.component.css',
})
export class SettingsWindowComponent {
  private readonly access = inject(McpAccessService);
  private readonly windowControls = inject(PLATFORM) !== 'macos';
  private readonly status = this.access.status;

  private readonly request = signal<PaneRequest>({
    pane: new URLSearchParams(location.search).get('pane') === 'mcp' ? 'mcp' : 'general',
  });

  private readonly sidebarConnections = computed<readonly SidebarConnection[]>(() =>
    this.access.connections().map((row) => ({
      id: row.id,
      name: row.name,
      level: toSharingLevel(row),
    })),
  );

  /**
   * The page shown: the one picked in the sidebar while it is still there. A request for Agents opens its first
   * connection (what people come to change most), or Apps when there is none.
   */
  private readonly page = linkedSignal<
    { request: PaneRequest; connections: readonly SidebarConnection[] },
    SettingsPage
  >({
    source: () => ({ request: this.request(), connections: this.sidebarConnections() }),
    computation: ({ request, connections }, previous) => {
      // Before the status loads there is nothing to pick from, so Apps then is a stand-in, not a choice to keep.
      const sameRequest = previous?.source.request === request;
      const kept =
        sameRequest && (previous.value === 'general' || previous.source.connections.length > 0)
          ? previous.value
          : undefined;
      if (
        kept !== undefined &&
        (!kept.startsWith('connection:') ||
          connections.some((connection) => `connection:${connection.id}` === kept))
      ) {
        return kept;
      }
      if (request.pane === 'general') {
        return 'general';
      }
      const [first] = connections;
      return first ? `connection:${first.id}` : 'apps';
    },
  });

  /** The Agents page shown, or null on General. */
  private readonly agentsPage = computed<AgentsPage | null>(() => {
    const page = this.page();
    return page === 'general' ? null : page;
  });

  /** "2 added" beside Apps: Claude Code and the other apps that have Oxbow. */
  private readonly appsAdded = computed(() => {
    const status = this.status();
    if (!status) {
      return null;
    }
    const added =
      (status.claudeCode === 'registered' ? 1 : 0) +
      status.apps.filter((app) => app.registration === 'registered').length;
    return added === 0 ? null : `${added} added`;
  });

  private readonly pageArea = viewChild.required<ElementRef<HTMLElement>>('pageArea');

  constructor() {
    // Activity then opens on calls already read, their SQL already laid out.
    const activity = inject(McpActivityCacheService);
    const formats = inject(SqlFormatCacheService);
    activity.prefetch();
    effect(() => {
      const entries = activity.prefetched();
      const engines = new Map(this.access.connections().map((row) => [row.id, row.engine]));
      if (!entries || engines.size === 0) {
        return;
      }
      for (const entry of entries) {
        if (entry.sql) {
          void formats.format(
            (entry.connectionId && engines.get(entry.connectionId)) || 'postgres',
            entry.sql,
          );
        }
      }
    });
    // Every page opens at its top, not where the one before was scrolled to.
    effect(() => {
      this.page();
      this.pageArea().nativeElement.scrollTop = 0;
    });
    unlistenOnDestroy(inject(AppIpcService).onSettingsPane((pane) => this.request.set({ pane })));
  }

  private connectionPage(id: string): SettingsPage {
    return `connection:${id}`;
  }
}
