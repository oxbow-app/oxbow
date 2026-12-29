import { TestBed } from '@angular/core/testing';
import { WritableSignal, signal } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { QueryAutosaveService } from '@queries/query-autosave.service';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { FileStamp } from '@sql-files/ipc/sql-file';
import { SqlFilesIpcService } from '@sql-files/ipc/sql-files-ipc.service';
import { SqlFilesService } from '@sql-files/sql-files.service';
import { TabsService } from '@tabs/tabs.service';

const STAMP: FileStamp = { modifiedMs: 1, size: 8 };
const NEWER: FileStamp = { modifiedMs: 2, size: 9 };

describe('SqlFilesService', () => {
  let files: SqlFilesService;
  let tabs: TabsService;
  let scripts: Map<string, WritableSignal<string>>;
  let disk: Map<string, { text: string; stamp: FileStamp }>;
  let written: { path: string; text: string; expected: FileStamp | null }[];
  let savePath: string | null;
  let flushed: string[];

  const settle = () => new Promise((resolve) => setTimeout(resolve));
  const scriptOf = (tabId: string): WritableSignal<string> => {
    const script = scripts.get(tabId) ?? signal('');
    scripts.set(tabId, script);
    return script;
  };

  beforeEach(() => {
    scripts = new Map();
    disk = new Map([['/q/report.sql', { text: 'select 1', stamp: STAMP }]]);
    written = [];
    savePath = '/q/saved.sql';
    flushed = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SqlFilesIpcService,
          useValue: {
            read: (path: string) => {
              const file = disk.get(path);
              return file === undefined
                ? Promise.reject({ kind: 'sqlFileMissing' } satisfies IpcError)
                : Promise.resolve(file);
            },
            write: (path: string, text: string, expected: FileStamp | null) => {
              const current = disk.get(path)?.stamp ?? null;
              if (expected !== null && current !== expected) {
                return Promise.reject({ kind: 'sqlFileChanged' } satisfies IpcError);
              }
              written.push({ path, text, expected });
              disk.set(path, { text, stamp: NEWER });
              return Promise.resolve(NEWER);
            },
            stamp: (path: string) => Promise.resolve(disk.get(path)?.stamp ?? null),
          },
        },
        {
          provide: DialogIpcService,
          useValue: {
            openFile: () => Promise.resolve('/q/report.sql'),
            savePath: () => Promise.resolve(savePath),
          },
        },
        {
          provide: QueryAutosaveService,
          useValue: { flush: (tabId: string) => Promise.resolve(void flushed.push(tabId)) },
        },
        { provide: QUERY_SCRIPTS, useValue: { scriptOf } },
      ],
    });
    files = TestBed.inject(SqlFilesService);
    tabs = TestBed.inject(TabsService);
  });

  it('opens a file in a tab named after it, with its text, and selects the open tab next time', async () => {
    await files.open();
    await settle();
    const [tab] = tabs.tabs();

    expect(tab).toMatchObject({
      kind: 'query',
      title: 'report.sql',
      file: { path: '/q/report.sql' },
    });
    expect(scriptOf(tab.id)()).toBe('select 1');
    expect(files.openPath('/q/report.sql')).toBe(tab.id);
    expect(tabs.tabs()).toHaveLength(1);
  });

  it('marks a tab edited until Save writes its file, and holds its close meanwhile', async () => {
    const tabId = files.openPath('/q/report.sql');
    await settle();
    scriptOf(tabId).set('select 2');

    expect(files.editedIds().has(tabId)).toBe(true);
    tabs.requestClose(tabId);
    expect(tabs.closeHeld().map((tab) => tab.id)).toEqual([tabId]);
    tabs.cancelClose();

    await files.save(tabId);

    expect(written).toEqual([{ path: '/q/report.sql', text: 'select 2', expected: STAMP }]);
    expect(files.editedIds().has(tabId)).toBe(false);
  });

  it('refuses to save over a file another program changed, and offers to reload or overwrite', async () => {
    const tabId = files.openPath('/q/report.sql');
    await settle();
    scriptOf(tabId).set('mine');
    disk.set('/q/report.sql', { text: 'theirs', stamp: NEWER });

    await files.save(tabId);

    expect(written).toEqual([]);
    expect(files.stateOf(tabId)?.conflict).toBe('changed');

    await files.overwrite(tabId);

    expect(disk.get('/q/report.sql')?.text).toBe('mine');
    expect(files.stateOf(tabId)?.conflict).toBeNull();
  });

  it('reads again a file changed on disk when the tab has no edits, and warns when it has', async () => {
    const tabId = files.openPath('/q/report.sql');
    await settle();
    disk.set('/q/report.sql', { text: 'select 3', stamp: NEWER });

    await files.checkDisk();

    expect(scriptOf(tabId)()).toBe('select 3');

    scriptOf(tabId).set('mine');
    disk.set('/q/report.sql', { text: 'select 4', stamp: { modifiedMs: 3, size: 8 } });
    await files.checkDisk();

    expect(scriptOf(tabId)()).toBe('mine');
    expect(files.stateOf(tabId)?.conflict).toBe('changed');
  });

  it('ties a saved query tab to the file Save As writes, keeping the tab', async () => {
    const tab = tabs.openQuery({ id: 'q1', name: 'Report' });
    scriptOf(tab.id).set('select 9');

    await files.saveAs(tab.id);

    expect(written).toEqual([{ path: '/q/saved.sql', text: 'select 9', expected: null }]);
    expect(tabs.tabs()).toEqual([
      {
        kind: 'query',
        id: tab.id,
        title: 'saved.sql',
        queryId: null,
        file: { path: '/q/saved.sql' },
      },
    ]);
    expect(tabs.queryTabOf('q1')).toBeUndefined();
    expect(tabs.openQuery({ id: 'q1', name: 'Report' }).id).not.toBe(tab.id);
  });

  it('saves a saved query at once instead of writing a file', async () => {
    const tab = tabs.openQuery({ id: 'q1', name: 'Report' });

    await files.save(tab.id);

    expect(flushed).toEqual([tab.id]);
    expect(written).toEqual([]);
  });
});
