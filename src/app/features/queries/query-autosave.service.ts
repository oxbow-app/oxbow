import {
  DOCUMENT,
  Service,
  WritableSignal,
  effect,
  inject,
  signal,
  untracked,
} from '@angular/core';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { TabsService } from '@tabs/tabs.service';
import { QueryTab } from '@tabs/models/workspace-tab';
import { AgentSqlOrigin } from '@tabs/models/agent-sql-origin';
import { SessionStateService } from '@session/session-state.service';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';

/** How long the script must stay unchanged before it is saved. */
export const AUTOSAVE_DELAY_MS = 600;

type Tracked = { queryId: string; script: WritableSignal<string> };
type AgentTab = QueryTab & { queryId: null; fromAgent: AgentSqlOrigin };

/**
 * Saves the script of every open query tab by itself, like a document in VS Code: about 600 ms after the
 * last keystroke, and at once when the tab closes, the window loses focus, the connection is left or the user
 * presses ⌘S (`flush`). A save runs in the background and never holds up typing. When one fails, `errorOf`
 * says so for the tab's inline message, and the next edit (or blur, close, ⌘S) tries again.
 *
 * A tab with SQL an agent left is saved only once its script differs from what the agent sent: then it becomes a
 * new saved query, and from there on it is saved like any other.
 */
@Service()
export class QueryAutosaveService {
  private readonly saved = inject(SavedQueriesService);
  private readonly tabs = inject(TabsService);
  private readonly scripts = inject(QUERY_SCRIPTS);
  private readonly sessionState = inject(SessionStateService);

  /** The query tabs seen on the last sync, by tab id. Kept so a closed tab's script can still be saved. */
  private tracked = new Map<string, Tracked>();
  /** The script each tab had when it was last looked at, to tell an edit from an unrelated change. */
  private readonly seen = new Map<string, string>();
  private readonly timers = new Map<string, ReturnType<typeof setTimeout>>();
  private readonly failures = signal<ReadonlyMap<string, string>>(new Map());
  /** Agent tabs being saved as a query, so one edit after another saves each only once. */
  private readonly adopting = new Set<string>();

  constructor() {
    effect(() => this.sync());
    this.sessionState.onLeaving(() => this.flushAll());
    listenUntilDestroyed(inject(DOCUMENT).defaultView, 'blur', () => void this.flushAll());
  }

  /**
   * What went wrong the last time this query was saved; null when it saved fine. An agent's tab that could not be
   * saved yet goes by its tab id.
   */
  errorOf(queryOrTabId: string): string | null {
    return this.failures().get(queryOrTabId) ?? null;
  }

  /** Saves the tab's script now (⌘S); a script that is already saved is left alone. */
  flush(tabId: string): Promise<void> {
    this.clearTimer(tabId);
    const entry = this.tracked.get(tabId);
    return entry === undefined ? Promise.resolve() : this.save(entry);
  }

  /** Saves every open query tab now. */
  async flushAll(): Promise<void> {
    await Promise.all([...this.tracked.keys()].map((tabId) => this.flush(tabId)));
  }

  /** Follows the open query tabs: schedules a save for each edited script and flushes the closed tabs. */
  private sync(): void {
    const open = new Map<string, Tracked>();
    const edited: string[] = [];
    for (const tab of this.tabs.tabs()) {
      const tracked = tab.kind === 'query' ? this.scripts.scriptOf(tab.id) : undefined;
      if (tab.kind !== 'query' || tracked === undefined) {
        continue;
      }
      const script = tracked();
      if (tab.queryId === null) {
        this.keepIfEdited(tab, script);
        continue;
      }
      open.set(tab.id, { queryId: tab.queryId, script: tracked });
      if (this.seen.get(tab.id) !== script) {
        this.seen.set(tab.id, script);
        edited.push(tab.id);
      }
    }
    untracked(() => {
      const previous = this.tracked;
      this.tracked = open;
      this.closeRemoved(previous);
      edited.forEach((tabId) => this.schedule(tabId));
    });
  }

  /** Saves an agent's tab as a new query once its script is no longer what the agent sent. */
  private keepIfEdited(tab: QueryTab, script: string): void {
    const fromAgent = tab.fromAgent;
    if (fromAgent === undefined || script === fromAgent.sql || this.adopting.has(tab.id)) {
      return;
    }
    this.adopting.add(tab.id);
    untracked(() => void this.adopt({ ...tab, queryId: null, fromAgent }));
  }

  private async adopt(tab: AgentTab): Promise<void> {
    const sql = this.scripts.scriptOf(tab.id)?.() ?? '';
    const failure = await this.saved.saveAgentQuery(tab.id, tab.fromAgent.title, sql);
    this.adopting.delete(tab.id);
    if (failure !== null) {
      this.failures.update((all) => new Map(all).set(tab.id, failure));
    }
  }

  private closeRemoved(previous: ReadonlyMap<string, Tracked>): void {
    for (const [tabId, entry] of previous) {
      if (this.tracked.has(tabId)) {
        continue;
      }
      this.clearTimer(tabId);
      this.seen.delete(tabId);
      void this.save(entry);
    }
  }

  private schedule(tabId: string): void {
    this.clearTimer(tabId);
    const entry = this.tracked.get(tabId);
    if (entry === undefined || !this.isEdited(entry)) {
      return;
    }
    this.timers.set(
      tabId,
      setTimeout(() => {
        this.timers.delete(tabId);
        void this.flush(tabId);
      }, AUTOSAVE_DELAY_MS),
    );
  }

  /** Whether the script differs from the saved query. Unknown while the query list is still loading. */
  private isEdited({ queryId, script }: Tracked): boolean {
    const query = this.saved.queries().find((candidate) => candidate.id === queryId);
    return query !== undefined && query.sql !== script();
  }

  private clearTimer(tabId: string): void {
    clearTimeout(this.timers.get(tabId));
    this.timers.delete(tabId);
  }

  private async save({ queryId, script }: Tracked): Promise<void> {
    const failure = await this.saved.saveScript(queryId, () => script());
    this.failures.update((all) => {
      const next = new Map(all);
      if (failure === null) {
        next.delete(queryId);
      } else {
        next.set(queryId, failure);
      }
      return next;
    });
  }
}
