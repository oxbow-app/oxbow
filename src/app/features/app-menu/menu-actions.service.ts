import { DOCUMENT, DestroyRef, Service, computed, inject } from '@angular/core';
import { AppIpcService } from '@core/ipc/app/app-ipc.service';
import { MenuAction } from '@core/ipc/app/menu-action';
import { MenuIpcService } from '@core/ipc/app/menu-ipc.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';
import { KeyboardShortcutsService } from '@keyboard-shortcuts/keyboard-shortcuts.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { UpdatesService } from '@updates/updates.service';
import { isDesktopApp } from '@core/ipc/is-desktop-app';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { PLATFORM } from '@shared/platform/platform.token';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { menuShortcutFor } from './menu-shortcut-for';
import { QuerySession } from '@query-tabs/query-session';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { ActiveResultService } from '@result-status/active-result.service';
import { ZoomService } from '@shared/display/zoom.service';
import { SqlFilesService } from '@sql-files/sql-files.service';
import { OpenAnythingService } from '@open-anything/open-anything.service';
import { TableViewsService } from '@structure/table-views.service';
import { ConnectionActionsService } from '@connection-actions/connection-actions.service';

/**
 * Availability and dispatch for the native menu's workspace actions. The popup takes a snapshot when opened;
 * dispatch checks it again so a stale menu event cannot act on a different screen. Quit asks about unsaved
 * grid edits and saves the queries before ending the app.
 */
@Service()
export class MenuActionsService {
  private readonly ipc = inject(MenuIpcService);
  private readonly app = inject(AppIpcService);
  private readonly document = inject(DOCUMENT);
  private readonly destroyRef = inject(DestroyRef);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly savedQueries = inject(SavedQueriesService);
  private readonly queries = inject(QuerySessionsService);
  private readonly activeResult = inject(ActiveResultService);
  private readonly updates = inject(UpdatesService);
  private readonly keyboardShortcuts = inject(KeyboardShortcutsService);
  private readonly zoom = inject(ZoomService);
  private readonly files = inject(SqlFilesService);
  private readonly openAnything = inject(OpenAnythingService);
  private readonly tableViews = inject(TableViewsService);
  private readonly connectionActions = inject(ConnectionActionsService);
  private readonly platform = inject(PLATFORM);

  /** Snapshot for the popup, also checked again when a menu event arrives. */
  readonly enabledActions = computed<readonly MenuAction[]>(() => {
    const actions: MenuAction[] = [
      'quit',
      'checkForUpdates',
      'openKeyboardShortcuts',
      'actualSize',
      'zoomIn',
      'zoomOut',
    ];
    if (!this.sessionState.connected()) {
      return actions;
    }
    actions.push(
      'newTab',
      'openFile',
      'openAnything',
      'openAgentActivity',
      'searchData',
      'backUp',
      'restore',
      'disconnect',
    );
    if (this.connectionActions.administersServer()) {
      actions.push('openProcesses', 'openUsers');
    }
    if (this.tabs.active() !== null) {
      actions.push('closeTab');
    }
    if (this.tabs.active()?.kind === 'query') {
      actions.push('save', 'saveAs');
    }
    if (this.tabs.active()?.kind === 'table') {
      actions.push('toggleStructure');
    }
    const query = this.activeQuery();
    if (query?.canRun()) {
      actions.push('run', 'runAll', 'explain');
    }
    if (query?.canStop() || this.activeResult.state()?.rowCount?.counting()) {
      actions.push('stop');
    }
    const run = this.activeResult.state()?.run;
    if (
      run &&
      run.columns().length > 0 &&
      run.status() !== 'failed' &&
      run.status() !== 'cancelled'
    ) {
      actions.push('transpose');
    }
    return actions;
  });

  /**
   * Starts handling menu choices and the shortcuts the webview handles itself (`menuShortcutFor`). Outside
   * the Tauri window there is no menu, so only the shortcuts work.
   */
  listen(): void {
    listenUntilDestroyed(this.document, 'keydown', (event) => this.onKeydown(event), {
      destroyRef: this.destroyRef,
    });
    if (!isDesktopApp()) {
      return;
    }
    unlistenOnDestroy(
      this.ipc.onAction((action) => this.perform(action)),
      this.destroyRef,
    );
  }

  perform(action: MenuAction): void {
    if (!this.enabledActions().includes(action)) {
      return;
    }
    if (action === 'quit') {
      void this.quit();
      return;
    }
    if (action === 'checkForUpdates') {
      void this.updates.checkNow();
      return;
    }
    if (action === 'openKeyboardShortcuts') {
      this.keyboardShortcuts.showing.set(true);
      return;
    }
    if (action === 'actualSize' || action === 'zoomIn' || action === 'zoomOut') {
      this.zoom.step(action);
      return;
    }
    if (!this.sessionState.connected()) {
      return;
    }
    switch (action) {
      case 'newTab':
        void this.savedQueries.create();
        return;
      case 'closeTab':
        this.tabs.closeActive();
        return;
      case 'openFile':
        void this.files.open();
        return;
      case 'openAnything':
        this.openAnything.toggle();
        return;
      case 'save':
      case 'saveAs':
        this.saveActive(action);
        return;
      case 'run':
        this.activeQuery()?.runCurrent();
        return;
      case 'runAll':
        this.activeQuery()?.runAll();
        return;
      case 'explain':
        this.activeQuery()?.explainCurrent();
        return;
      case 'stop':
        // A table tab's only statement that runs long is its row count.
        this.activeQuery()?.stop();
        void this.activeResult.state()?.rowCount?.cancel();
        return;
      case 'transpose':
        this.activeResult.state()?.transposed.update((transposed) => !transposed);
        return;
      case 'toggleStructure':
        this.toggleStructure();
        return;
      case 'openAgentActivity':
        if (this.sessionState.connected()) {
          this.tabs.openAgent();
        }
        return;
      case 'searchData':
        this.connectionActions.searchData();
        return;
      case 'backUp':
        this.connectionActions.backUp();
        return;
      case 'restore':
        this.connectionActions.restore();
        return;
      case 'openProcesses':
        this.connectionActions.openServer('processes');
        return;
      case 'openUsers':
        this.connectionActions.openServer('users');
        return;
      case 'disconnect':
        this.connectionActions.disconnect();
        return;
    }
  }

  /** Leaves the workspace like Disconnect (asking, then saving the queries) and only then ends the app. */
  private async quit(): Promise<void> {
    if (this.sessionState.connected() && !(await this.sessionState.leave())) {
      return;
    }
    await this.app.quit();
  }

  private onKeydown(event: KeyboardEvent): void {
    const action = menuShortcutFor(event, this.platform);
    if (action === null || event.defaultPrevented) {
      return;
    }
    event.preventDefault();
    if (action === 'openSettings') {
      void this.app.openSettings('general').catch(() => undefined);
      return;
    }
    this.perform(action);
  }

  /** Save and Save As… act on the active query tab. */
  private saveActive(action: 'save' | 'saveAs'): void {
    const tab = this.tabs.active();
    if (tab?.kind !== 'query') {
      return;
    }
    void (action === 'save' ? this.files.save(tab.id) : this.files.saveAs(tab.id));
  }

  /** Table Structure flips the active table tab between its rows and its structure. */
  private toggleStructure(): void {
    const tab = this.tabs.active();
    if (tab?.kind !== 'table') {
      return;
    }
    this.tableViews.toggle(tab.id);
  }

  private activeQuery(): QuerySession | undefined {
    const tab = this.tabs.active();
    return tab?.kind === 'query' ? this.queries.get(tab.id) : undefined;
  }
}
