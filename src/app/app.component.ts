import { Component, Injector, computed, inject, linkedSignal } from '@angular/core';
import { BackupSheetComponent } from '@backup/backup-sheet/backup-sheet.component';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { RestoreSheetComponent } from '@backup/restore-sheet/restore-sheet.component';
import { ConnectionsHomeComponent } from '@connections/connections-home/connections-home.component';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { StartupConnectingComponent } from '@session/startup-connecting/startup-connecting.component';
import { ImportSheetComponent } from '@data-import/import-sheet/import-sheet.component';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { DataSearchTabComponent } from '@data-search/data-search-tab/data-search-tab.component';
import { DiagramTabComponent } from '@diagram/diagram-tab/diagram-tab.component';
import { DiagramToolbarComponent } from '@diagram/toolbar/diagram-toolbar.component';
import { DefinitionTabComponent } from '@definitions/definition-tab/definition-tab.component';
import { DefinitionToolbarComponent } from '@definitions/definition-toolbar/definition-toolbar.component';
import { KeyboardShortcutsSheetComponent } from '@keyboard-shortcuts/keyboard-shortcuts-sheet/keyboard-shortcuts-sheet.component';
import { KeyboardShortcutsService } from '@keyboard-shortcuts/keyboard-shortcuts.service';
import { TableSelection } from '@schema/models/table-selection';
import { TableViewsService } from '@structure/table-views.service';
import { WorkspaceTabContentDirective } from '@tabs/workspace-tab-content.directive';
import { TabsService } from '@tabs/tabs.service';
import { NoTabsComponent } from '@window/no-tabs/no-tabs.component';
import { TabConnectingComponent } from '@window/tab-connecting/tab-connecting.component';
import { WindowActivityDirective } from '@window/window-activity/window-activity.directive';
import { WindowFullscreenDirective } from '@window/window-fullscreen/window-fullscreen.directive';
import { WindowShellComponent } from '@window/window-shell/window-shell.component';
import { SessionStateService } from '@session/session-state.service';
import { SettingsWindowComponent } from '@settings/settings-window/settings-window.component';
import { isSettingsWindow } from '@shared/runtime/is-settings-window';
import { AgentConnectionComponent } from '@mcp/agent-connection/agent-connection.component';
import { ProcessesTabComponent } from '@server-admin/processes/processes-tab/processes-tab.component';
import { UsersTabComponent } from '@server-admin/users/users-tab/users-tab.component';
import { SidebarComponent } from '@sidebar/sidebar/sidebar.component';
import { QueryTabComponent } from '@query-tabs/query-tab/query-tab.component';
import { QueryToolbarComponent } from '@query-tabs/query-toolbar/query-toolbar.component';
import { ResultStatusComponent } from '@result-status/result-status/result-status.component';
import { StatusExportComponent } from '@result-status/status-export/status-export.component';
import { SelectionSummaryComponent } from '@result-status/selection-summary/selection-summary.component';
import { TableTabComponent } from '@table-tabs/table-tab/table-tab.component';
import { TableToolbarComponent } from '@table-tabs/table-toolbar/table-toolbar.component';
import { UpdateNoticeComponent } from '@updates/update-notice/update-notice.component';
import { WaitingProposalsComponent } from '@mcp/proposals/waiting-proposals/waiting-proposals.component';
import { OpenAnythingPaletteComponent } from '@open-anything/open-anything-palette/open-anything-palette.component';
import { OpenAnythingService } from '@open-anything/open-anything.service';

/**
 * The composition root: the start screen until a connection opens, then the window shell with each feature in
 * its slot — the sidebar sections (tables, views, saved queries), a query or table tab per open tab, the active tab's toolbar and
 * the active result's status.
 */
@Component({
  selector: 'app-root',
  imports: [
    ConnectionsHomeComponent,
    StartupConnectingComponent,
    SettingsWindowComponent,
    AgentConnectionComponent,
    ProcessesTabComponent,
    UsersTabComponent,
    DataSearchTabComponent,
    WindowShellComponent,
    WorkspaceTabContentDirective,
    NoTabsComponent,
    TabConnectingComponent,
    SidebarComponent,
    QueryTabComponent,
    QueryToolbarComponent,
    TableTabComponent,
    TableToolbarComponent,
    DiagramTabComponent,
    DiagramToolbarComponent,
    DefinitionTabComponent,
    DefinitionToolbarComponent,
    ResultStatusComponent,
    StatusExportComponent,
    SelectionSummaryComponent,
    WaitingProposalsComponent,
    UpdateNoticeComponent,
    ImportSheetComponent,
    BackupSheetComponent,
    RestoreSheetComponent,
    KeyboardShortcutsSheetComponent,
    OpenAnythingPaletteComponent,
  ],
  hostDirectives: [WindowActivityDirective, WindowFullscreenDirective],
  templateUrl: './app.component.html',
  styleUrl: './app.component.css',
})
export class AppComponent {
  private readonly keyboardShortcuts = inject(KeyboardShortcutsService);
  /** This webview is the Settings window (opened at `/settings`), not the workspace. */
  private readonly settingsWindow = isSettingsWindow();
  private readonly sessionState = inject(SessionStateService);
  private readonly lastConnection = inject(LastConnectionService);
  private readonly tabs = inject(TabsService);
  private readonly imports = inject(ImportSheetService);
  private readonly backups = inject(BackupSheetsService);
  private readonly injector = inject(Injector);
  private readonly views = inject(TableViewsService);
  private readonly openAnything = inject(OpenAnythingService);

  /** The sidebar search text, for the sidebar sections; cleared for every session (connection or database). */
  private readonly schemaFilter = linkedSignal({
    source: this.sessionState.sessionId,
    computation: () => '',
  });

  private readonly activeQueryTab = computed(() => {
    const tab = this.tabs.active();
    return tab?.kind === 'query' ? tab : null;
  });
  /**
   * The active tab when it reads the database, which waits for the session. Checked here and not with an `@if`
   * around the toolbars: content projection matches `shellToolbar` only on a block with a single root element.
   */
  private readonly activeDatabaseTab = computed(() =>
    this.sessionState.connected() ? this.tabs.active() : null,
  );
  private readonly activeTableTab = computed(() => {
    const tab = this.activeDatabaseTab();
    return tab?.kind === 'table' ? tab : null;
  });
  private readonly activeDiagramTab = computed(() => {
    const tab = this.activeDatabaseTab();
    return tab?.kind === 'diagram' ? tab : null;
  });
  private readonly activeDefinitionTab = computed(() => {
    const tab = this.activeDatabaseTab();
    return tab?.kind === 'definition' ? tab : null;
  });

  /** ⌘T, the tab bar's "+" and the empty state: a new saved query, with the focus in its editor. */
  private async newQuery(): Promise<void> {
    // Loaded on demand like the rest of the workspace code, so the first paint stays light.
    const { SavedQueriesService } = await import('@queries/saved-queries.service');
    await this.injector.get(SavedQueriesService).create();
  }

  /** A query tab renamed in the tab bar: saved like a rename from the sidebar, which retitles the tab. */
  private async renameQuery(rename: { queryId: string; name: string }): Promise<void> {
    const { SavedQueriesService } = await import('@queries/saved-queries.service');
    await this.injector.get(SavedQueriesService).rename(rename.queryId, rename.name);
  }

  private openTable(selection: TableSelection): void {
    this.tabs.openTable({ schema: selection.schema, table: selection.table }, selection.kind);
  }

  private openStructure(selection: TableSelection): void {
    const tab = this.tabs.openTable(
      { schema: selection.schema, table: selection.table },
      selection.kind,
    );
    this.views.show(tab.id, 'structure');
  }
}
