import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import {
  Component,
  DOCUMENT,
  ElementRef,
  computed,
  contentChild,
  inject,
  model,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { TabContent, TabPanel, Tabs } from '@angular/aria/tabs';
import { LucideChevronDown, LucideDatabase, LucideUnplug } from '@lucide/angular';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionLayoutService } from '@connections/groups/connection-layout.service';
import { HostKeyPromptComponent } from '@connections/host-key-prompt/host-key-prompt.component';
import { UnknownHostKey } from '@connections/models/unknown-host-key';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { ErrorDescription } from '@shared/errors/error-description';
import { connectionMenuItems } from './connection-menu-items';
import { ConnectionActionsService } from '@connection-actions/connection-actions.service';
import { DatabaseSwitcherComponent } from '@sidebar/database-switcher/database-switcher.component';
import { EngineLabelPipe } from '@shared/engines/engine-label.pipe';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SearchFieldComponent } from '@shared/search-field/search-field.component';
import { WidthHandleDirective } from '@shared/width-handle/width-handle.directive';
import { WindowMinimumService } from '@window/window-minimum/window-minimum.service';
import { TabBarComponent } from '@tabs/tab-bar/tab-bar.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { tabCommandFor } from '@tabs/tab-command-for';
import { isOnlyPrimaryModifier } from '@shared/platform/is-only-primary-modifier';
import { PLATFORM } from '@shared/platform/platform.token';
import { AppMenuButtonComponent } from '@app-menu/app-menu-button/app-menu-button.component';
import { WorkspaceTabContentDirective } from '@tabs/workspace-tab-content.directive';
import { TabsService } from '@tabs/tabs.service';
import { StatusBarComponent } from '@window/status-bar/status-bar.component';
import { SessionStateService } from '@session/session-state.service';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { SqlFilesService } from '@sql-files/sql-files.service';
import { StoredPreference } from '@shared/preferences/stored-preference';
import { storedNumberInRange } from '@shared/preferences/stored-number-in-range';
import { DefinitionSessionsService } from '@definitions/definition-sessions.service';

/**
 * The connected window: sidebar (title bar strip for the traffic lights, or on Windows and Linux the ≡ menu
 * button with the connection header beside it; connection header, search field) and
 * main area (tab bar, toolbar, content, status bar). Features are projected into its slots:
 *
 * - `[shellSidebar]`: the scrolling sidebar body (schema tree). Filter it with `sidebarFilter`.
 * - `[shellToolbar]`: the 44px toolbar of the active tab; the row only shows while a tab is open.
 * - `<ng-template shellTabContent let-tab>`: what each tab shows (editor and results, or a table grid). Each open
 *   tab gets its own panel, rendered on first selection and kept alive while the tab is open.
 * - `[shellEmpty]`: the content area when no tab is open.
 * - `[shellStatus]`: the left side of the status bar (counts, pagination, timing).
 * - `[shellStatusEnd]`: the far right of the status bar, after the time zone (Export).
 *
 * It also owns the window shortcuts: ⌘T, ⌘W, ⌘1–9 for tabs and ⌘F for the sidebar search (Ctrl on Windows and
 * Linux).
 */
/** Sidebar width bounds in pixels; `initial` matches `--size-sidebar`. */
const SIDEBAR_LIMITS = { min: 240, max: 480, initial: 280 } as const;
const SIDEBAR_WIDTH_KEY = 'oxbow.sidebarWidth';
/**
 * The width the sidebar always leaves to the tabs, in pixels: every window toolbar fits it in its compact form
 * (names cut, buttons as icons), so no toolbar has to scroll or overlap. As in a macOS split view, the window's
 * minimum width is the sidebar's plus this, and dragging the sidebar stops where the tabs would get less.
 */
const CONTENT_MIN_WIDTH = 620;

@Component({
  selector: 'app-window-shell',
  imports: [
    Tabs,
    TabPanel,
    TabContent,
    NgTemplateOutlet,
    TabBarComponent,
    StatusBarComponent,
    SearchFieldComponent,
    WidthHandleDirective,
    IconButtonComponent,
    DatabaseSwitcherComponent,
    EngineLabelPipe,
    LucideDatabase,
    LucideUnplug,
    LucideChevronDown,
    ErrorMessageComponent,
    HostKeyPromptComponent,
    ConfirmSheetComponent,
    AppMenuButtonComponent,
  ],
  templateUrl: './window-shell.component.html',
  styleUrl: './window-shell.component.css',
  host: {
    '(document:keydown)': 'onKeydown($event)',
    '[style.--sidebar-width.px]': 'shownSidebarWidth()',
    '(window:resize)': 'measureWindow()',
  },
})
export class WindowShellComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly lastConnection = inject(LastConnectionService);
  /** A file is the only database of its connection, so there is nothing to switch to. */
  private readonly switchesDatabase = computed(() => {
    const connection = this.sessionState.connection();
    return connection === null || ENGINE_TRAITS[connection.engine].switchesDatabase;
  });
  private readonly tabs = inject(TabsService);
  private readonly files = inject(SqlFilesService);
  private readonly definitions = inject(DefinitionSessionsService);
  /** Tabs with edits not saved to their file or applied to their object, for the tab bar's dot. */
  private readonly editedIds = computed<ReadonlySet<string>>(
    () => new Set([...this.files.editedIds(), ...this.definitions.editedIds()]),
  );
  private readonly store = inject(ConnectionsStoreService);
  private readonly layout = inject(ConnectionLayoutService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly connectionActions = inject(ConnectionActionsService);
  private readonly platform = inject(PLATFORM);
  /**
   * Outside macOS the ≡ menu button takes the traffic lights' place at the top left, and the connection header
   * moves up beside it into the strip the traffic lights needed.
   */
  private readonly hasMenuButton = this.platform !== 'macos';

  /** What the user typed in the sidebar search field. */
  readonly sidebarFilter = model('');
  /** ⌘T or the tab bar's "+": the user asked for a new query. The parent creates it. */
  readonly newQuery = output<void>();
  /** A query tab was renamed in the tab bar. The parent saves the new name. */
  readonly renameQuery = output<{ queryId: string; name: string }>();

  /** The sidebar's width in pixels, dragged on its trailing edge and remembered on this Mac. */
  private readonly sidebarWidth = new StoredPreference(
    SIDEBAR_WIDTH_KEY,
    storedNumberInRange(SIDEBAR_LIMITS.min, SIDEBAR_LIMITS.max, SIDEBAR_LIMITS.initial),
  );
  private readonly sidebarLimits = SIDEBAR_LIMITS;
  private readonly view = inject(DOCUMENT).defaultView;
  private readonly windowWidth = signal(this.view?.innerWidth ?? Infinity);
  /** How wide the sidebar may be in this window, leaving `CONTENT_MIN_WIDTH` to the tabs. */
  private readonly sidebarMax = computed(() =>
    Math.max(
      SIDEBAR_LIMITS.min,
      Math.min(SIDEBAR_LIMITS.max, this.windowWidth() - CONTENT_MIN_WIDTH),
    ),
  );
  /**
   * The remembered width. Only a window already narrower than it allows (opened on a smaller screen) narrows it,
   * since the window's minimum keeps the room otherwise.
   */
  private readonly shownSidebarWidth = computed(() =>
    Math.min(this.sidebarWidth.value(), this.sidebarMax()),
  );
  /** Where a sidebar drag writes `--sidebar-width` directly, frame by frame. */
  private readonly hostElement = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** The Agent Activity, server and Search Data tabs lay out their own controls, so they get no toolbar row. */
  private readonly hasToolbar = computed(() => {
    const kind = this.tabs.active()?.kind;
    return kind !== undefined && kind !== 'agent' && kind !== 'server' && kind !== 'search';
  });

  /**
   * The alert for tabs held on close because they have unsaved changes: grid edits not saved to the database,
   * or a file tab's edits not saved to its file.
   */
  private readonly discardPrompt = computed(() => {
    const held = this.tabs.closeHeld();
    if (held.length === 0) {
      return null;
    }
    // A query tab can also hold grid edits in its results, so only edits to its file count as a file's.
    const edited = this.files.editedIds();
    const files = held.every((tab) => tab.kind === 'query' && edited.has(tab.id));
    return held.length === 1
      ? {
          heading: `Discard changes to “${held[0].title}”?`,
          message: `Its edits haven’t been saved to ${files ? 'its file' : 'the database'}.`,
        }
      : {
          heading: `Discard changes in ${held.length} tabs?`,
          message: `Their edits haven’t been saved to ${files ? 'their files' : 'the database'}.`,
        };
  });

  /** Why the last switch to another connection failed; cleared by the next attempt. */
  private readonly switchError = signal<ErrorDescription | null>(null);
  /** The SSH server the last switch hit without knowing its host key: trusting it switches again. */
  private readonly switchHostKey = signal<UnknownHostKey | null>(null);
  /** The connection the last switch was for, to switch again once its SSH server is trusted. */
  private switchAttempt: ConnectionConfig | null = null;

  private readonly tabContent = contentChild(WorkspaceTabContentDirective);
  private readonly search = viewChild.required(SearchFieldComponent);

  constructor() {
    inject(WindowMinimumService).follow(this.shownSidebarWidth, CONTENT_MIN_WIDTH);
  }

  private measureWindow(): void {
    this.windowWidth.set(this.view?.innerWidth ?? Infinity);
  }

  /**
   * The connection name was clicked, or right-clicked: the saved connections, Back Up…, Restore…, Search Data…,
   * the server's tabs, Manage Connections… and Disconnect, under it.
   */
  private openConnectionMenu(event: MouseEvent): void {
    event.preventDefault();
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const actions = this.connectionActions;
    const saved = this.store.connections.hasValue() ? this.store.connections.value() : [];
    void this.menus.popup(
      connectionMenuItems(saved, this.layout.layout(), this.sessionState.connection()?.id ?? null, {
        switchTo: (connection) => void this.switchTo(connection),
        backUp: () => actions.backUp(),
        restore: () => actions.restore(),
        searchData: () => actions.searchData(),
        manage: () => actions.disconnect(),
        disconnect: () => actions.disconnect(),
        openServer: actions.administersServer() ? (page) => actions.openServer(page) : undefined,
      }),
      { x: box.left, y: box.bottom },
    );
  }

  /** Switches to another saved connection; a failure shows under the header and leaves this one connected. */
  private async switchTo(connection: ConnectionConfig): Promise<void> {
    this.switchError.set(null);
    this.switchHostKey.set(null);
    this.switchAttempt = connection;
    try {
      await this.sessionState.switchConnection(connection);
    } catch (rejection) {
      const error = toIpcError(rejection);
      if (error.kind === 'sshUnknownHostKey') {
        this.switchHostKey.set(error);
      } else {
        this.switchError.set(describeIpcError(error));
      }
    }
  }

  /** After the user trusted the SSH server's key: switches again to the connection that hit it. */
  private switchAgain(): void {
    if (this.switchAttempt !== null) {
      void this.switchTo(this.switchAttempt);
    }
  }

  private onKeydown(event: KeyboardEvent): void {
    if (this.isFindInSidebar(event)) {
      event.preventDefault();
      this.search().focus();
      return;
    }
    const command = tabCommandFor(event, this.platform);
    if (command === null) {
      return;
    }
    event.preventDefault();
    switch (command.kind) {
      case 'new':
        this.newQuery.emit();
        return;
      case 'closeActive':
        this.tabs.closeActive();
        return;
      case 'select':
        this.tabs.selectPosition(command.position);
        return;
    }
  }

  /** ⌘F, except inside the SQL editor, where it opens the editor's own search. */
  private isFindInSidebar(event: KeyboardEvent): boolean {
    if (!isOnlyPrimaryModifier(event, this.platform) || event.key.toLowerCase() !== 'f') {
      return false;
    }
    return !(event.target instanceof Element && event.target.closest('.cm-editor'));
  }
}
