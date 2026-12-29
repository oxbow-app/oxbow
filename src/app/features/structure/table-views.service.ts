import { Service, inject, linkedSignal } from '@angular/core';
import { TableTab, WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { TableView, TableViewState } from '@structure/models/table-view-state';

const INITIAL: TableViewState = { view: 'data', revision: 0 };

type Entry = { tab: TableTab; state: TableViewState };

/**
 * Data or Structure, per open table tab. A tab starts on Data; closing it forgets its choice, so reopening
 * the table starts on Data again.
 */
@Service()
export class TableViewsService {
  private readonly tabs = inject(TabsService);

  /** Keyed by tab id, but kept only for the same tab object: a closed and reopened table starts over. */
  private readonly entries = linkedSignal<readonly WorkspaceTab[], ReadonlyMap<string, Entry>>({
    source: this.tabs.tabs,
    computation: (tabs, previous) => {
      const next = new Map<string, Entry>();
      for (const tab of tabs) {
        const kept = previous?.value.get(tab.id);
        if (tab.kind === 'table' && kept?.tab === tab) {
          next.set(tab.id, kept);
        }
      }
      return next;
    },
  });

  /** The view of the tab with this id; Data until the user switches. */
  view(tabId: string): TableView {
    return this.state(tabId).view;
  }

  /** How many times the tab's structure was refreshed; a resource that reads it reloads on Refresh. */
  revision(tabId: string): number {
    return this.state(tabId).revision;
  }

  show(tabId: string, view: TableView): void {
    this.update(tabId, (state) => ({ ...state, view }));
  }

  /** Structure when the tab shows its rows, its rows when it shows the structure. */
  toggle(tabId: string): void {
    this.update(tabId, (state) => ({
      ...state,
      view: state.view === 'data' ? 'structure' : 'data',
    }));
  }

  /** Reads the tab's structure from the server again. */
  reload(tabId: string): void {
    this.update(tabId, (state) => ({ ...state, revision: state.revision + 1 }));
  }

  private state(tabId: string): TableViewState {
    return this.entries().get(tabId)?.state ?? INITIAL;
  }

  private update(tabId: string, change: (state: TableViewState) => TableViewState): void {
    const tab = this.tabs.tabs().find((open) => open.id === tabId);
    if (tab?.kind !== 'table') {
      return;
    }
    this.entries.update((entries) =>
      new Map(entries).set(tabId, { tab, state: change(entries.get(tabId)?.state ?? INITIAL) }),
    );
  }
}
