import {
  Component,
  DestroyRef,
  afterNextRender,
  computed,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { HistoryPopoverStateService } from '@history/history-popover-state.service';
import { QueryAutosaveService } from '@queries/query-autosave.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { SqlEditorComponent } from '@editor/sql-editor/sql-editor.component';
import { SplitHandleDirective } from '@shared/split-handle/split-handle.directive';
import { QueryTab as QueryTabModel } from '@tabs/models/workspace-tab';
import { SessionStateService } from '@session/session-state.service';
import { QuerySession } from '@query-tabs/query-session';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { ResultTabsComponent } from '@query-tabs/result-tabs/result-tabs.component';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { matchesShortcut } from '@shared/platform/matches-shortcut';
import { historyShortcut } from '@history/history-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';
import { ColumnCatalogService } from '@schema/names/column-catalog.service';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { TabsService } from '@tabs/tabs.service';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { draftNoticeText } from '@query-tabs/draft-notice-text';
import { LucideBot, LucideX } from '@lucide/angular';
import { FileNoticeComponent } from '@sql-files/file-notice/file-notice.component';
import { SqlFilesService } from '@sql-files/sql-files.service';
import { TableLinkOpenerService } from '@query-tabs/table-link-opener.service';
import { ParametersPanelComponent } from '@query-parameters/parameters-panel/parameters-panel.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';

/** The editor's share of the tab's height when it opens, and after a double-click on the splitter. */
const INITIAL_EDITOR_SHARE = 0.45;

/**
 * A query tab: the SQL editor on top, its results below, and a draggable splitter between them. The state
 * lives in the tab's `QuerySession`, which this component disposes when the tab closes.
 */
@Component({
  selector: 'app-query-tab',
  imports: [
    SqlEditorComponent,
    SplitHandleDirective,
    ResultTabsComponent,
    IconButtonComponent,
    LucideBot,
    LucideX,
    FileNoticeComponent,
    ParametersPanelComponent,
    ConfirmSheetComponent,
  ],
  templateUrl: './query-tab.component.html',
  styleUrl: './query-tab.component.css',
  host: {
    '[style.grid-template-rows]': 'rows()',
    '(keydown)': 'toggleHistory($event)',
    '(keydown.meta.s)': 'save($event)',
    '(keydown.control.s)': 'save($event)',
  },
})
export class QueryTabComponent {
  private readonly sessions = inject(QuerySessionsService);
  private readonly sessionState = inject(SessionStateService);
  private readonly catalog = inject(SchemaCatalogService);
  private readonly columns = inject(ColumnCatalogService);
  private readonly history = inject(HistoryPopoverStateService);
  private readonly savedQueries = inject(SavedQueriesService);
  private readonly autosave = inject(QueryAutosaveService);
  private readonly files = inject(SqlFilesService);
  private readonly tableLinks = inject(TableLinkOpenerService);
  private readonly tabs = inject(TabsService);
  private readonly platform = inject(PLATFORM);

  readonly tab = input.required<QueryTabModel>();

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? 'postgres');
  private readonly initialShare = INITIAL_EDITOR_SHARE;
  /**
   * The editor takes the focus when it is ready, unless the sidebar is renaming a new query or an agent opened
   * the tab behind the one the user is working in.
   */
  private readonly autofocus = computed(
    () => this.savedQueries.renamingId() === null && this.tab().fromAgent === undefined,
  );
  /** Why the last autosave failed, until an edit or ⌘S saves it. */
  private readonly saveError = computed(() => {
    const tab = this.tab();
    return this.autosave.errorOf(tab.queryId ?? tab.id);
  });
  /** Whose SQL this is and what it does, while the tab shows an agent's SQL. */
  private readonly agentNotice = computed(() => {
    const origin = this.tab().fromAgent;
    return origin === undefined ? null : draftNoticeText(origin);
  });
  /** The tab's file when it needs a decision (changed or removed on disk) or failed to read or save. */
  private readonly fileNotice = computed(() => {
    const state = this.files.stateOf(this.tab().id);
    return state !== undefined && (state.conflict !== null || state.error !== null) ? state : null;
  });
  private readonly editorShare = signal(INITIAL_EDITOR_SHARE);
  /** The notices row (empty most of the time), the editor, the splitter and the results. */
  private readonly rows = computed(() => {
    const share = this.editorShare();
    return `auto minmax(0, ${share}fr) auto minmax(0, ${1 - share}fr)`;
  });

  private readonly editor = viewChild(SqlEditorComponent);
  /** Held apart from `session()`, which no longer finds the session once the tab is closed. */
  private attached: QuerySession | undefined;

  private dismissAgentNotice(): void {
    this.tabs.dismissAgentNotice(this.tab().id);
  }

  /**
   * ⌘Y on macOS, Ctrl+H on Windows and Linux, from anywhere in the tab (the editor, the results), opens or closes
   * the History popover.
   */
  private toggleHistory(event: KeyboardEvent): void {
    if (!matchesShortcut(event, historyShortcut(this.platform), this.platform)) {
      return;
    }
    event.preventDefault();
    this.history.toggle();
  }

  /**
   * ⌘S (Ctrl+S on Windows and Linux): a saved query is saved now instead of waiting for the autosave, with no
   * dialog; a file tab writes its file. ⇧⌘S is Save As, through the menu.
   */
  private save(event: Event): void {
    if (!this.isCommandKey(event) || (event as KeyboardEvent).shiftKey) {
      return;
    }
    event.preventDefault();
    void this.files.save(this.tab().id);
  }

  /** The key bindings above listen for both ⌘ and Ctrl; only the platform's command key counts. */
  private isCommandKey(event: Event): boolean {
    return event instanceof KeyboardEvent && isPrimaryModifier(event, this.platform);
  }

  constructor() {
    afterNextRender(() => {
      this.attached = this.session();
      this.attached?.attachEditor(this.editor() ?? null);
    });
    inject(DestroyRef).onDestroy(() => this.attached?.dispose());
  }
}
