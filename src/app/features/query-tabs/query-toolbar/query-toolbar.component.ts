import { Component, DestroyRef, computed, inject, input, signal } from '@angular/core';
import { LucideCheck, LucideClipboardCopy, LucideDatabase } from '@lucide/angular';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { agentReport } from '@query-tabs/agent-report';
import { EditorToolbarComponent } from '@editor/toolbar/editor-toolbar.component';
import { HistoryPopoverComponent } from '@history/history-popover/history-popover.component';
import { QueryTab } from '@tabs/models/workspace-tab';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { fileName } from '@shared/files/file-name';
import { ManualCommitButtonComponent } from '@transaction/manual-commit-button/manual-commit-button.component';

/** How long Copy for Agent shows that it copied. */
const COPIED_MS = 1500;

/**
 * The window toolbar while a query tab is active: where it runs, then Manual Commit, Copy for Agent, History,
 * Format, Run All, Stop and Run.
 */
@Component({
  selector: 'app-query-toolbar',
  imports: [
    EditorToolbarComponent,
    HistoryPopoverComponent,
    IconButtonComponent,
    LucideCheck,
    LucideClipboardCopy,
    LucideDatabase,
    ManualCommitButtonComponent,
  ],
  templateUrl: './query-toolbar.component.html',
  styleUrl: './query-toolbar.component.css',
})
export class QueryToolbarComponent {
  private readonly sessions = inject(QuerySessionsService);
  private readonly sessionState = inject(SessionStateService);

  readonly tab = input.required<QueryTab>();

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly connectionId = computed(() => this.sessionState.connection()?.id ?? null);
  /**
   * The database the statements run on, or the connection's name when it names none. A database file shows by
   * its name: its whole path would push the buttons out, so it goes in the tooltip.
   */
  private readonly target = computed(() => {
    const connection = this.sessionState.connection();
    if (connection === null) {
      return '';
    }
    if (connection.database === null) {
      return connection.name;
    }
    return ENGINE_TRAITS[connection.engine].fileBased
      ? fileName(connection.database)
      : connection.database;
  });
  private readonly targetTitle = computed(() => this.sessionState.connection()?.database ?? '');
  /** Set for a moment after Copy for Agent copied, so the button shows it. */
  private readonly copied = signal(false);
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.copiedTimer));
  }

  /**
   * Copies the tab's SQL and the error of its last run, with the connection they ran on, for the user to paste
   * into an agent's chat. Nothing goes to an agent by itself.
   */
  private async copyForAgent(): Promise<void> {
    const connection = this.sessionState.connection();
    const session = this.session();
    if (connection === null || session === undefined) {
      return;
    }
    const report = agentReport({
      connectionName: connection.name,
      engine: connection.engine,
      database: connection.database,
      sql: session.script(),
      messages: session.messages(),
    });
    try {
      await navigator.clipboard.writeText(report);
    } catch {
      return;
    }
    this.copied.set(true);
    clearTimeout(this.copiedTimer);
    this.copiedTimer = setTimeout(() => this.copied.set(false), COPIED_MS);
  }
}
