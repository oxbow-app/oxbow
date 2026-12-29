import { Service, computed, signal } from '@angular/core';
import { TableKind } from '@core/ipc/common/table-kind';
import { TableRef } from '@core/ipc/common/table-ref';
import {
  AgentTab,
  DataSearchTab,
  DefinitionTab,
  DiagramTab,
  QueryTab,
  ServerPage,
  ServerTab,
  TableTab,
  WorkspaceTab,
} from '@tabs/models/workspace-tab';
import { TabList } from '@tabs/models/tab-list';
import { AgentSqlOrigin } from '@tabs/models/agent-sql-origin';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { AGENT_TAB_ID } from './agent-tab-id';
import { definitionTabId } from './definition-tab-id';
import { diagramTabId } from './diagram-tab-id';
import { queryTabId } from './query-tab-id';
import { tableTabId } from './table-tab-id';
import { moveTab } from './move-tab';

/**
 * The workspace's open tabs. The tab bar and the ⌘T / ⌘W / ⌘1–9 shortcuts drive it, and the schema tree calls
 * `openTable`. The window shell renders one panel per tab; toolbars and the status bar follow `active()`.
 */
@Service()
export class TabsService {
  private readonly list = signal<TabList>({ tabs: [], activeId: null });
  private readonly resets = signal(0);
  private readonly guards: ((id: string) => boolean)[] = [];
  private readonly held = signal<readonly WorkspaceTab[]>([]);
  /** Answers `confirmDiscard` once the user confirms or cancels the hold it started. */
  private answer: ((discard: boolean) => void) | null = null;

  readonly tabs = computed(() => this.list().tabs);
  readonly activeId = computed(() => this.list().activeId);
  readonly active = computed(() => this.tabs().find((tab) => tab.id === this.activeId()) ?? null);
  /**
   * Bumped by `reset`. A tab id can come back after a reset (the same query or table reopened), so per-tab
   * state keyed by id (`QuerySessions`) also keys on this to tell the new tab from the old one.
   */
  readonly generation = this.resets.asReadonly();
  /** Tabs the user asked to close that have unsaved changes; the window asks before discarding them. */
  readonly closeHeld = this.held.asReadonly();

  /**
   * Opens the tab showing a saved query after the active one and selects it; an open one is selected. A tab
   * that showed the query before Save As tied it to a file keeps its id, so this one gets another.
   */
  openQuery(query: { id: string; name: string }): QueryTab {
    const open = this.tabs().find(
      (tab): tab is QueryTab => tab.kind === 'query' && tab.queryId === query.id,
    );
    if (open !== undefined) {
      this.select(open.id);
      return open;
    }
    const tab: QueryTab = {
      kind: 'query',
      id: this.freeId(queryTabId(query.id)),
      title: query.name,
      queryId: query.id,
    };
    this.open(tab);
    return tab;
  }

  /** Opens a tab tied to the `.sql` file at `path`, titled `title`, and selects it; an open one is selected. */
  openFile(path: string, title: string): QueryTab {
    const open = this.fileTabOf(path);
    if (open !== undefined) {
      this.select(open.id);
      return open;
    }
    const tab: QueryTab = {
      kind: 'query',
      id: this.freeId(queryTabId(`file:${path}`)),
      title,
      queryId: null,
      file: { path },
    };
    this.open(tab);
    return tab;
  }

  /** The open tab tied to the file at `path`, if any. */
  fileTabOf(path: string): QueryTab | undefined {
    return this.tabs().find(
      (tab): tab is QueryTab => tab.kind === 'query' && tab.file?.path === path,
    );
  }

  /**
   * Ties query tab `id` to the file at `path` (Save As): from now on it shows the file, titled `title`, and no
   * longer a saved query or an agent's SQL. The tab keeps its id, its place and its results.
   */
  bindFile(id: string, path: string, title: string): void {
    this.updateQueryTab(id, ({ fromAgent: _, ...tab }) => ({
      ...tab,
      title,
      queryId: null,
      file: { path },
    }));
  }

  /**
   * Opens a tab with SQL an agent left, after the active one, without selecting it: the user may be typing
   * elsewhere. With no tab open it is selected, as there is nothing to take the place of.
   */
  openAgentQuery(id: string, title: string, fromAgent: AgentSqlOrigin): QueryTab {
    const tab: QueryTab = {
      kind: 'query',
      id: queryTabId(`agent-${id}`),
      title,
      queryId: null,
      fromAgent,
    };
    this.list.update(({ tabs, activeId }) => {
      const activeIndex = tabs.findIndex((open) => open.id === activeId);
      const at = activeIndex === -1 ? tabs.length : activeIndex + 1;
      return { tabs: [...tabs.slice(0, at), tab, ...tabs.slice(at)], activeId: activeId ?? tab.id };
    });
    return tab;
  }

  /** The id of the tab showing saved query `queryId`, if one is open. A tab tied to a file shows no query. */
  queryTabOf(queryId: string): string | undefined {
    return this.tabs().find((tab) => tab.kind === 'query' && tab.queryId === queryId)?.id;
  }

  /** Makes the agent's tab `id` the tab of `query`, now that its SQL is saved; its notice stays. */
  adopt(id: string, query: { id: string; name: string }): void {
    this.updateQueryTab(id, (tab) => ({ ...tab, queryId: query.id, title: query.name }));
  }

  /** Hides the notice of the agent's SQL on tab `id`. */
  dismissAgentNotice(id: string): void {
    this.updateQueryTab(id, ({ fromAgent: _, ...tab }) => tab);
  }

  /** Gives an open tab a new title (its saved query was renamed). */
  retitle(id: string, title: string): void {
    this.list.update(({ tabs, activeId }) => ({
      tabs: tabs.map((tab) => (tab.id === id && tab.title !== title ? { ...tab, title } : tab)),
      activeId,
    }));
  }

  /**
   * Selects the tab browsing `table` (a table unless `tableKind` says otherwise), opening it first if there is
   * none.
   */
  openTable(table: TableRef, tableKind: TableKind = 'table'): TableTab {
    const tab: TableTab = {
      kind: 'table',
      id: tableTabId(table),
      title: table.table,
      table,
      tableKind,
    };
    this.open(tab);
    return tab;
  }

  /** Selects the tab with `schema`'s diagram, opening it first if there is none. */
  openDiagram(schema: string): DiagramTab {
    const tab: DiagramTab = { kind: 'diagram', id: diagramTabId(schema), title: schema, schema };
    this.open(tab);
    return tab;
  }

  /** Selects the tab editing `object`'s definition (a function, procedure or trigger), opening it first. */
  openDefinition(object: ObjectSelection): DefinitionTab {
    const tab: DefinitionTab = {
      kind: 'definition',
      id: definitionTabId(object),
      title: object.ref.name,
      object,
    };
    this.open(tab);
    return tab;
  }

  /** Selects the Agent Activity tab, opening it first if there is none. */
  openAgent(): AgentTab {
    const tab: AgentTab = { kind: 'agent', id: AGENT_TAB_ID, title: 'Agent Activity' };
    this.open(tab);
    return tab;
  }

  /** Selects the Search Data tab, opening it first if there is none. */
  openDataSearch(): DataSearchTab {
    const tab: DataSearchTab = { kind: 'search', id: 'data-search', title: 'Search Data' };
    this.open(tab);
    return tab;
  }

  /** `id`, or `id` with a number after it when a tab already has that id. */
  private freeId(id: string): string {
    const taken = new Set(this.tabs().map((tab) => tab.id));
    let candidate = id;
    for (let copy = 2; taken.has(candidate); copy++) {
      candidate = `${id}:${copy}`;
    }
    return candidate;
  }

  /** Selects the Processes or Users tab, opening it first if there is none. */
  openServer(page: ServerPage): ServerTab {
    const tab: ServerTab = {
      kind: 'server',
      id: `server-${page}`,
      title: page === 'processes' ? 'Processes' : 'Users',
      page,
    };
    this.open(tab);
    return tab;
  }

  private updateQueryTab(id: string, change: (tab: QueryTab) => QueryTab): void {
    this.list.update(({ tabs, activeId }) => ({
      tabs: tabs.map((tab) => (tab.id === id && tab.kind === 'query' ? change(tab) : tab)),
      activeId,
    }));
  }

  /** Inserts `tab` after the active tab and selects it; a tab with the same id is selected instead. */
  open(tab: WorkspaceTab): void {
    this.list.update(({ tabs, activeId }) => {
      if (tabs.some((open) => open.id === tab.id)) {
        return { tabs, activeId: tab.id };
      }
      const activeIndex = tabs.findIndex((open) => open.id === activeId);
      const at = activeIndex === -1 ? tabs.length : activeIndex + 1;
      return { tabs: [...tabs.slice(0, at), tab, ...tabs.slice(at)], activeId: tab.id };
    });
  }

  /** Closes the tab. Closing the active tab selects the one to its right, or to its left at the end. */
  close(id: string): void {
    this.list.update(({ tabs, activeId }) => {
      const index = tabs.findIndex((tab) => tab.id === id);
      if (index === -1) {
        return { tabs, activeId };
      }
      const remaining = tabs.filter((tab) => tab.id !== id);
      if (id !== activeId) {
        return { tabs: remaining, activeId };
      }
      const next = remaining[Math.min(index, remaining.length - 1)];
      return { tabs: remaining, activeId: next?.id ?? null };
    });
  }

  /**
   * Registers a check for unsaved changes in a tab (the table tabs' pending grid edits). Closing a tab through
   * `requestClose` holds it in `closeHeld` while any check says it has some.
   */
  addCloseGuard(hasUnsavedChanges: (id: string) => boolean): void {
    this.guards.push(hasUnsavedChanges);
  }

  /**
   * Closes the tab as the user asked (tab bar, ⌘W, menus): at once, or, with unsaved changes, held until
   * `confirmClose` or `cancelClose`. Several requests in a row (Close Other Tabs) gather in one hold.
   */
  requestClose(id: string): void {
    const tab = this.tabs().find((open) => open.id === id);
    if (tab === undefined) {
      return;
    }
    if (!this.guards.some((hasUnsavedChanges) => hasUnsavedChanges(id))) {
      this.close(id);
      return;
    }
    this.held.update((held) => (held.some((other) => other.id === id) ? held : [...held, tab]));
  }

  /**
   * Before leaving every tab at once (disconnecting, switching database, quitting): resolves true at once when no
   * tab has unsaved changes; otherwise holds those tabs, so the window asks, and resolves with the answer. The
   * tabs stay open either way: the caller resets them once it has left, so if leaving fails (the other
   * connection does not open) they are still there with their edits.
   */
  confirmDiscard(): Promise<boolean> {
    const unsaved = this.tabs().filter((tab) =>
      this.guards.some((hasUnsavedChanges) => hasUnsavedChanges(tab.id)),
    );
    if (unsaved.length === 0) {
      return Promise.resolve(true);
    }
    this.answer?.(false);
    this.held.set(unsaved);
    return new Promise((resolve) => (this.answer = resolve));
  }

  /**
   * Discards the held tabs' changes by closing them. A hold from `confirmDiscard` only answers yes; its caller
   * closes every tab when it leaves.
   */
  confirmClose(): void {
    const held = this.held();
    this.held.set([]);
    if (this.answer !== null) {
      this.settle(true);
      return;
    }
    for (const tab of held) {
      this.close(tab.id);
    }
  }

  /** Keeps the held tabs open and shows the first one, so its changes are in view. */
  cancelClose(): void {
    const [first] = this.held();
    this.held.set([]);
    if (first !== undefined) {
      this.select(first.id);
    }
    this.settle(false);
  }

  private settle(discard: boolean): void {
    const answer = this.answer;
    this.answer = null;
    answer?.(discard);
  }

  closeActive(): void {
    const activeId = this.activeId();
    if (activeId === null) {
      return;
    }
    this.requestClose(activeId);
  }

  select(id: string): void {
    if (!this.tabs().some((tab) => tab.id === id)) {
      return;
    }
    this.list.update(({ tabs }) => ({ tabs, activeId: id }));
  }

  /** Moves the open tab `id` to index `to` (clamped), keeping the active tab; the saved layout follows the order. */
  move(id: string, to: number): void {
    this.list.update(({ tabs, activeId }) => ({ tabs: moveTab(tabs, id, to), activeId }));
  }

  /** Selects the tab at `position` (1-based, as in ⌘1). Like Safari, ⌘9 always selects the last tab. */
  selectPosition(position: number): void {
    const tabs = this.tabs();
    const tab = position === 9 ? tabs.at(-1) : tabs[position - 1];
    if (!tab) {
      return;
    }
    this.select(tab.id);
  }

  /** Closes every tab, for a new connection. */
  reset(): void {
    this.resets.update((count) => count + 1);
    this.held.set([]);
    this.settle(false);
    this.list.set({ tabs: [], activeId: null });
  }
}
