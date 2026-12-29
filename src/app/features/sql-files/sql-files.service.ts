import { DOCUMENT, Service, computed, inject, signal } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { FileFilter } from '@core/ipc/app/file-filter';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { QueryAutosaveService } from '@queries/query-autosave.service';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { QueryTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { FileStamp } from '@sql-files/ipc/sql-file';
import { SqlFilesIpcService } from '@sql-files/ipc/sql-files-ipc.service';
import { FileState } from '@sql-files/models/file-state';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';
import { fileName } from './file-name';

const SQL_FILTERS: readonly FileFilter[] = [{ name: 'SQL', extensions: ['sql'] }];

/**
 * The query tabs tied to `.sql` files (File › Open…, Save As…). Unlike saved queries they are never saved by
 * themselves: Save writes the file, and closing a tab with edits asks first. When the window comes back to
 * the front, each file is checked on disk: one another program changed is read again when the tab has no
 * edits, and otherwise the tab shows a notice to reload it or keep its own text.
 */
@Service()
export class SqlFilesService {
  private readonly ipc = inject(SqlFilesIpcService);
  private readonly dialog = inject(DialogIpcService);
  private readonly tabs = inject(TabsService);
  private readonly scripts = inject(QUERY_SCRIPTS);
  private readonly autosave = inject(QueryAutosaveService);

  private readonly states = signal<ReadonlyMap<string, FileState>>(new Map());

  /** The file tabs whose script differs from their file, for the tab bar's mark. */
  readonly editedIds = computed<ReadonlySet<string>>(
    () =>
      new Set(
        this.fileTabs()
          .filter((tab) => this.isEdited(tab.id))
          .map((tab) => tab.id),
      ),
  );

  private readonly fileTabs = computed(() =>
    this.tabs
      .tabs()
      .filter((tab): tab is QueryTab => tab.kind === 'query' && tab.file !== undefined),
  );

  constructor() {
    this.tabs.addCloseGuard((id) => this.isEdited(id));
    listenUntilDestroyed(inject(DOCUMENT).defaultView, 'focus', () => void this.checkDisk());
  }

  /** What is known about tab `tabId`'s file; undefined for a tab with no file. */
  stateOf(tabId: string): FileState | undefined {
    return this.states().get(tabId);
  }

  /** File › Open…: picks a `.sql` file and opens it in a tab, or selects the tab that has it. */
  async open(): Promise<void> {
    let path: string | null;
    try {
      path = await this.dialog.openFile(SQL_FILTERS);
    } catch {
      return;
    }
    if (path !== null) {
      this.openPath(path);
    }
  }

  /**
   * Opens the file at `path` in a tab (or selects the tab that has it) and returns the tab's id at once; the
   * text arrives when the file is read. A file that cannot be read leaves the tab open with the reason.
   */
  openPath(path: string): string {
    const open = this.tabs.fileTabOf(path);
    if (open !== undefined) {
      this.tabs.select(open.id);
      return open.id;
    }
    const tab = this.tabs.openFile(path, fileName(path));
    this.setState(tab.id, { path, savedText: null, stamp: null, conflict: null, error: null });
    void this.load(tab.id);
    return tab.id;
  }

  /**
   * Save (⌘S, File › Save): writes a file tab to its file, refusing when another program changed the file
   * since; a saved query is saved now instead of waiting for the autosave.
   */
  async save(tabId: string): Promise<void> {
    const state = this.stateOf(tabId);
    if (state === undefined) {
      await this.autosave.flush(tabId);
      return;
    }
    if (state.savedText === null) {
      return;
    }
    await this.write(tabId, state.path, state.stamp);
  }

  /** Save As… (⇧⌘S): writes the query tab to a new file and ties the tab to it. */
  async saveAs(tabId: string): Promise<void> {
    const tab = this.tabs.tabs().find((open) => open.id === tabId);
    if (tab?.kind !== 'query') {
      return;
    }
    let path: string | null;
    try {
      path = await this.dialog.savePath(tab.file?.path ?? `${tab.title}.sql`, SQL_FILTERS);
    } catch {
      return;
    }
    if (path === null) {
      return;
    }
    if (tab.file?.path !== path) {
      // Another tab may have that file open; this tab takes it over.
      const other = this.tabs.fileTabOf(path);
      if (other !== undefined && other.id !== tabId) {
        this.tabs.close(other.id);
      }
    }
    await this.write(tabId, path, null);
  }

  /** The notice's Overwrite: writes the tab's text over the file another program changed or removed. */
  async overwrite(tabId: string): Promise<void> {
    const state = this.stateOf(tabId);
    if (state !== undefined) {
      await this.write(tabId, state.path, null);
    }
  }

  /** The notice's Reload: drops the tab's edits and reads the file again. */
  reload(tabId: string): Promise<void> {
    return this.load(tabId);
  }

  /** Looks at every open file on disk and reads again the ones another program changed. */
  async checkDisk(): Promise<void> {
    await Promise.all(this.fileTabs().map((tab) => this.check(tab.id)));
  }

  private async check(tabId: string): Promise<void> {
    const state = this.stateOf(tabId);
    if (state === undefined || state.savedText === null) {
      return;
    }
    let stamp: FileStamp | null;
    try {
      stamp = await this.ipc.stamp(state.path);
    } catch {
      return;
    }
    if (sameStamp(stamp, state.stamp)) {
      return;
    }
    if (stamp !== null && !this.isEdited(tabId)) {
      await this.load(tabId);
      return;
    }
    this.patch(tabId, { conflict: stamp === null ? 'deleted' : 'changed' });
  }

  private async load(tabId: string): Promise<void> {
    const state = this.stateOf(tabId);
    if (state === undefined) {
      return;
    }
    try {
      const file = await this.ipc.read(state.path);
      this.scripts.scriptOf(tabId)?.set(file.text);
      this.patch(tabId, { savedText: file.text, stamp: file.stamp, conflict: null, error: null });
    } catch (failure) {
      this.patch(tabId, { error: describe(toIpcError(failure)) });
    }
  }

  /** Writes the tab's script to `path`, refusing when the file is no longer `expected`; then ties the tab to it. */
  private async write(tabId: string, path: string, expected: FileStamp | null): Promise<void> {
    const script = this.scripts.scriptOf(tabId);
    if (script === undefined) {
      return;
    }
    const text = script();
    try {
      const stamp = await this.ipc.write(path, text, expected);
      this.tabs.bindFile(tabId, path, fileName(path));
      this.setState(tabId, { path, savedText: text, stamp, conflict: null, error: null });
    } catch (failure) {
      const error = toIpcError(failure);
      if (error.kind === 'sqlFileChanged') {
        this.patch(tabId, { conflict: 'changed', error: null });
        return;
      }
      this.patch(tabId, { error: describe(error) });
    }
  }

  /** Whether tab `tabId` is tied to a file and its script differs from what the file holds. */
  private isEdited(tabId: string): boolean {
    const state = this.stateOf(tabId);
    if (state === undefined || state.savedText === null) {
      return false;
    }
    const script = this.scripts.scriptOf(tabId);
    return script !== undefined && script() !== state.savedText;
  }

  private setState(tabId: string, state: FileState): void {
    this.states.update((all) => new Map(all).set(tabId, state));
  }

  private patch(tabId: string, change: Partial<FileState>): void {
    const state = this.stateOf(tabId);
    if (state !== undefined) {
      this.setState(tabId, { ...state, ...change });
    }
  }
}

function sameStamp(a: FileStamp | null, b: FileStamp | null): boolean {
  return a?.modifiedMs === b?.modifiedMs && a?.size === b?.size;
}

function describe(error: IpcError): string {
  return describeIpcError(error).title;
}
