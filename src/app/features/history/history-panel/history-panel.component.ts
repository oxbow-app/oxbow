import {
  Component,
  DestroyRef,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  debounced,
  inject,
  input,
  output,
  resource,
  signal,
  viewChild,
} from '@angular/core';
import { LucideCircleX, LucideCircleCheck, LucideX } from '@lucide/angular';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { HistoryIpcService } from '@history/ipc/history-ipc.service';
import { HistoryEntry } from '@history/ipc/history-entry';
import { formatEntryStats, previewSql } from '@history/format-entry-stats';
import { formatEntryTime } from '@history/format-entry-time';
import { HistoryGroup, HistoryRow } from '@history/models/history-group';
import { ButtonComponent } from '@shared/button/button.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { SearchFieldComponent } from '@shared/search-field/search-field.component';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { PLATFORM } from '@shared/platform/platform.token';

/** Entries listed for the current connection, and for all connections (the other connections' share of it). */
const OWN_LIMIT = 200;
const ALL_LIMIT = 400;
/** The search asks the backend this long after the last keystroke. */
const SEARCH_DELAY_MS = 200;
/** A click waits this long for a second one before it counts as a single click. */
const DOUBLE_CLICK_MS = 250;

/**
 * The query history list: a search box, the current connection's statements first and the other connections'
 * below. A click asks to insert the statement at the editor's cursor, a double-click (or ⌘↵ on the focused
 * entry) to run it; the × button (or Delete on the focused entry) removes it. Mount it when the history opens: it loads on creation.
 */
@Component({
  selector: 'app-history-panel',
  imports: [
    ButtonComponent,
    ErrorMessageComponent,
    IconButtonComponent,
    LucideCircleX,
    LucideCircleCheck,
    LucideX,
    SearchFieldComponent,
  ],
  templateUrl: './history-panel.component.html',
  styleUrl: './history-panel.component.css',
})
export class HistoryPanelComponent {
  private readonly ipc = inject(HistoryIpcService);
  private readonly connectionsStore = inject(ConnectionsStoreService);
  private readonly platform = inject(PLATFORM);
  private readonly injector = inject(Injector);
  private readonly search = viewChild.required(SearchFieldComponent);
  private readonly panel = viewChild.required<ElementRef<HTMLElement>>('panel');
  private pendingClick: ReturnType<typeof setTimeout> | undefined;

  /** The connection whose statements come first; null lists everything in one group. */
  readonly connectionId = input<string | null>(null);

  /** Insert this statement at the editor's cursor. */
  readonly insert = output<string>();
  /** Insert this statement and run it. */
  readonly run = output<string>();
  /** The Clear button was pressed; the parent asks for confirmation. */
  readonly clearRequested = output<void>();

  private readonly query = signal('');
  /** The search text once typing pauses; clearing the search applies at once. */
  private readonly searchText = debounced(
    () => this.query().trim(),
    (text) => (text === '' ? undefined : new Promise((done) => setTimeout(done, SEARCH_DELAY_MS))),
  );

  private readonly loaded = resource({
    params: () => ({
      connectionId: this.connectionId(),
      search: this.searchText.value() || undefined,
    }),
    loader: async ({ params }) => {
      const { connectionId, search } = params;
      const [own, all] = await Promise.all([
        connectionId === null ? [] : this.ipc.list({ connectionId, search, limit: OWN_LIMIT }),
        this.ipc.list({ search, limit: ALL_LIMIT }),
      ]);
      return { own, others: all.filter((entry) => entry.connectionId !== connectionId) };
    },
  });

  private readonly error = computed(() => {
    const error = this.loaded.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });
  private readonly loading = computed(() => this.loaded.isLoading() && !this.loaded.hasValue());

  private readonly groups = computed<HistoryGroup[]>(() => {
    if (!this.loaded.hasValue()) {
      return [];
    }
    const { own, others } = this.loaded.value();
    const now = Date.now();
    const names = new Map(
      (this.connectionsStore.connections.value() ?? []).map((c) => [c.id, c.name]),
    );
    const row = (entry: HistoryEntry, withConnection: boolean): HistoryRow => ({
      entry,
      preview: previewSql(entry.sql),
      when: formatEntryTime(now, entry.executedAtMs),
      stats: formatEntryStats(entry),
      connection: withConnection ? (names.get(entry.connectionId) ?? 'Deleted connection') : '',
    });
    const groups: HistoryGroup[] = [];
    if (own.length > 0) {
      groups.push({
        heading: others.length > 0 ? 'This connection' : '',
        rows: own.map((e) => row(e, false)),
      });
    }
    if (others.length > 0) {
      const heading = this.connectionId() === null ? '' : 'Other connections';
      groups.push({ heading, rows: others.map((e) => row(e, true)) });
    }
    return groups;
  });

  private readonly searching = computed(() => this.query().trim() !== '');
  private readonly empty = computed(
    () => !this.loading() && this.error() === null && this.groups().length === 0,
  );

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.pendingClick));
  }

  focusSearch(): void {
    this.search().focus();
  }

  /** ⌘↵ (Ctrl+Enter on Windows and Linux) on the focused entry runs it. */
  private runFromKeyboard(event: Event, entry: HistoryEntry): void {
    if (event instanceof KeyboardEvent && isPrimaryModifier(event, this.platform)) {
      this.run.emit(entry.sql);
    }
  }

  /** A click inserts after a short wait, unless it turns out to be the first half of a double-click. */
  private onClick(event: MouseEvent, entry: HistoryEntry): void {
    if (event.detail > 1) {
      return;
    }
    if (isPrimaryModifier(event, this.platform)) {
      this.run.emit(entry.sql);
      return;
    }
    // Enter on a focused entry also fires `click`, with no click count: nothing to wait for.
    if (event.detail === 0) {
      this.insert.emit(entry.sql);
      return;
    }
    clearTimeout(this.pendingClick);
    this.pendingClick = setTimeout(() => this.insert.emit(entry.sql), DOUBLE_CLICK_MS);
  }

  private onDoubleClick(entry: HistoryEntry): void {
    clearTimeout(this.pendingClick);
    this.run.emit(entry.sql);
  }

  /**
   * Deletes the entry and drops it from the list without loading again. Focus moves to the entry that takes
   * its place, so Delete can go on removing.
   */
  private async remove(entry: HistoryEntry): Promise<void> {
    const entries = [...this.panel().nativeElement.querySelectorAll<HTMLElement>('.entry')];
    const at = entries.findIndex((element) => element === document.activeElement);
    await this.ipc.delete(entry);
    this.loaded.update((loaded) =>
      loaded === undefined
        ? loaded
        : {
            own: loaded.own.filter((kept) => kept !== entry),
            others: loaded.others.filter((kept) => kept !== entry),
          },
    );
    if (at === -1) {
      return;
    }
    afterNextRender(
      () => {
        const left = this.panel().nativeElement.querySelectorAll<HTMLElement>('.entry');
        if (left.length === 0) {
          this.focusSearch();
          return;
        }
        left[Math.min(at, left.length - 1)].focus();
      },
      { injector: this.injector },
    );
  }

  /** ↓ from the search box and ↑/↓ between entries. */
  private onArrow(event: Event, direction: 1 | -1): void {
    const entries = [...this.panel().nativeElement.querySelectorAll<HTMLElement>('.entry')];
    if (entries.length === 0) {
      return;
    }
    event.preventDefault();
    const at = entries.findIndex((entry) => entry === document.activeElement);
    if (at === -1) {
      entries[direction === 1 ? 0 : entries.length - 1].focus();
      return;
    }
    const next = at + direction;
    if (next < 0) {
      this.focusSearch();
      return;
    }
    entries[Math.min(next, entries.length - 1)].focus();
  }
}
