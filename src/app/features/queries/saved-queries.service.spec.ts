import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SavedQuery } from '@queries/ipc/saved-query';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { REVEAL_SAVED_QUERIES } from '@queries/reveal-saved-queries.token';
import { QUERY_SCRIPTS } from '@tabs/query-scripts.token';
import { SavedQueriesService } from './saved-queries.service';
import { copyName } from './copy-name';
import { untitledName } from './untitled-name';

const saved = (id: string, name: string, sql: string): SavedQuery => ({
  id,
  connectionId: 'c1',
  name,
  sql,
  updatedAtMs: 1,
  folderId: null,
});

describe('SavedQueriesService', () => {
  let stored: SavedQuery[];
  let ipc: {
    list: ReturnType<typeof vi.fn>;
    save: ReturnType<typeof vi.fn>;
    rename: ReturnType<typeof vi.fn>;
    delete: ReturnType<typeof vi.fn>;
  };

  beforeEach(() => {
    localStorage.clear();
    stored = [saved('q1', 'Late shipments', 'select 1')];
    let next = 2;
    ipc = {
      list: vi.fn(async () => stored),
      save: vi.fn(async (draft: { id?: string; name: string; sql: string }) =>
        saved(draft.id ?? `q${next++}`, draft.name, draft.sql),
      ),
      rename: vi.fn(async (_c: string, id: string, name: string) => saved(id, name, 'select 1')),
      delete: vi.fn(async () => undefined),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: SavedQueriesIpcService, useValue: ipc },
        { provide: SessionsIpcService, useValue: {} },
        {
          provide: SessionStateService,
          useValue: {
            connection: signal({ id: 'c1' }),
            sessionId: signal('s1'),
            updateTimeZone: () => undefined,
          },
        },
      ],
    });
  });

  async function loaded(): Promise<SavedQueriesService> {
    const service = TestBed.inject(SavedQueriesService);
    await vi.waitFor(() => expect(service.queries().length).toBe(1));
    return service;
  }

  const tabs = (): TabsService => TestBed.inject(TabsService);
  const script = (tabId: string) => TestBed.inject(QUERY_SCRIPTS).scriptOf(tabId)!;

  it('opens a tab with the query name and SQL, and selects it again instead of opening a second', async () => {
    const service = await loaded();

    service.open(service.queries()[0]);
    service.open(service.queries()[0]);

    expect(
      tabs()
        .tabs()
        .map((tab) => tab.title),
    ).toEqual(['Late shipments']);
    expect(script(tabs().activeId()!)()).toBe('select 1');
    expect(service.activeQueryId()).toBe('q1');
  });

  it('creates "Untitled Query" saved, listed and open at once, with no rename', async () => {
    const service = await loaded();

    await service.create();

    expect(ipc.save).toHaveBeenCalledWith({
      connectionId: 'c1',
      name: 'Untitled Query',
      sql: '',
      folderId: null,
    });
    expect(service.queries().map((query) => query.name)).toEqual([
      'Untitled Query',
      'Late shipments',
    ]);
    expect(tabs().active()?.title).toBe('Untitled Query');
    expect(service.activeQueryId()).toBe('q2');
    expect(service.renamingId()).toBeNull();
  });

  it('numbers the next untitled queries', async () => {
    const service = await loaded();

    await service.create();
    await service.create();

    expect(service.queries().map((query) => query.name)).toEqual([
      'Untitled Query 2',
      'Untitled Query',
      'Late shipments',
    ]);
  });

  it('starts the inline rename only when asked to, and reveals the saved queries', async () => {
    const reveal = vi.fn();
    TestBed.configureTestingModule({
      providers: [{ provide: REVEAL_SAVED_QUERIES, useValue: reveal }],
    });
    const service = await loaded();

    await service.create({ rename: true });

    expect(service.renamingId()).toBe('q2');
    expect(reveal).toHaveBeenCalled();
  });

  it('creates a query holding the template SQL for a new table', async () => {
    const service = await loaded();

    await service.create({ sql: 'CREATE TABLE new_table ();' });

    expect(ipc.save).toHaveBeenCalledWith({
      connectionId: 'c1',
      name: 'Untitled Query',
      sql: 'CREATE TABLE new_table ();',
      folderId: null,
    });
    expect(script(tabs().activeId()!)()).toBe('CREATE TABLE new_table ();');
  });

  it('creates nothing and opens no tab when the save fails', async () => {
    const service = await loaded();
    ipc.save.mockRejectedValueOnce({ kind: 'savedQueriesIo' });

    await service.create();

    expect(service.queries().length).toBe(1);
    expect(tabs().tabs()).toEqual([]);
    expect(service.error()).not.toBeNull();
  });

  it('saveScript writes the script and keeps the name, and skips an unchanged script', async () => {
    const service = await loaded();

    expect(await service.saveScript('q1', () => 'select 42')).toBeNull();
    expect(await service.saveScript('q1', () => 'select 42')).toBeNull();

    expect(ipc.save).toHaveBeenCalledTimes(1);
    expect(ipc.save).toHaveBeenCalledWith({
      connectionId: 'c1',
      id: 'q1',
      name: 'Late shipments',
      sql: 'select 42',
    });
    expect(service.queries()[0].sql).toBe('select 42');
  });

  it('saveScript describes a failure instead of throwing, and leaves the list alone', async () => {
    const service = await loaded();
    ipc.save.mockRejectedValueOnce({ kind: 'savedQueriesIo' });

    const failure = await service.saveScript('q1', () => 'select 42');

    expect(failure).toContain('couldn’t read or write the saved queries');
    expect(service.queries()[0].sql).toBe('select 1');
    expect(service.error()).toBeNull();
  });

  it('closes the tab of a deleted query', async () => {
    const service = await loaded();
    service.open(service.queries()[0]);

    await service.remove('q1');

    expect(tabs().tabs()).toEqual([]);
    expect(service.queries()).toEqual([]);
  });

  it('retitles the open tab when the query is renamed', async () => {
    const service = await loaded();
    service.open(service.queries()[0]);

    await service.rename('q1', 'Renamed');

    expect(tabs().tabs()[0].title).toBe('Renamed');
  });

  it('duplicates a query as "<name> copy" and starts renaming the copy', async () => {
    const service = await loaded();

    await service.duplicate('q1');

    expect(ipc.save).toHaveBeenCalledWith({
      connectionId: 'c1',
      name: 'Late shipments copy',
      sql: 'select 1',
      folderId: null,
    });
    expect(service.queries().map((query) => query.name)).toEqual([
      'Late shipments copy',
      'Late shipments',
    ]);
    expect(service.renamingId()).toBe('q2');
  });

  it('sorts by name on request, numbers in order, and remembers the sort per connection', async () => {
    stored = [saved('q1', 'Query 10', ''), saved('q2', 'audit', ''), saved('q3', 'Query 2', '')];
    const service = TestBed.inject(SavedQueriesService);
    await vi.waitFor(() => expect(service.queries().length).toBe(3));
    expect(service.sort()).toBe('manual');
    expect(service.queries().map((query) => query.name)).toEqual(['Query 2', 'audit', 'Query 10']);

    service.setSort('name');

    expect(service.queries().map((query) => query.name)).toEqual(['audit', 'Query 2', 'Query 10']);
    expect(JSON.parse(localStorage.getItem('oxbow.querySort')!)).toEqual({ c1: 'name' });
  });

  it('copies the saved SQL to the clipboard', async () => {
    const service = await loaded();
    const writeText = vi.fn(async () => undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });

    await service.copySql('q1');

    expect(writeText).toHaveBeenCalledWith('select 1');
    vi.unstubAllGlobals();
  });

  it('reports a failed command in a line the user can act on', async () => {
    const service = await loaded();
    ipc.rename.mockRejectedValueOnce({ kind: 'savedQueriesIo' });

    await service.rename('q1', 'New');

    expect(service.error()).toContain('couldn’t read or write the saved queries');
    expect(service.queries()[0].name).toBe('Late shipments');
  });

  it('ignores a blank or unchanged name', async () => {
    const service = await loaded();
    await service.rename('q1', '   ');
    await service.rename('q1', 'Late shipments');
    expect(ipc.rename).not.toHaveBeenCalled();
  });
});

describe('untitledName', () => {
  it('numbers the name from 2 when it is taken', () => {
    expect(untitledName([])).toBe('Untitled Query');
    expect(untitledName(['untitled query'])).toBe('Untitled Query 2');
    expect(untitledName(['Untitled Query', 'Untitled Query 2'])).toBe('Untitled Query 3');
  });
});

describe('copyName', () => {
  it('numbers the copy from 2 when its name is taken', () => {
    expect(copyName('Report', ['Report'])).toBe('Report copy');
    expect(copyName('Report', ['Report', 'report copy'])).toBe('Report copy 2');
  });
});
