import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { ColumnCatalogService } from './column-catalog.service';

const id: ColumnMeta = { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true };

describe('ColumnCatalogService', () => {
  let loadColumns: ReturnType<typeof vi.fn>;
  let sessionId: ReturnType<typeof signal<string | null>>;
  let catalog: ColumnCatalogService;

  beforeEach(() => {
    loadColumns = vi.fn().mockResolvedValue([id]);
    sessionId = signal<string | null>('s1');
    TestBed.configureTestingModule({
      providers: [
        { provide: SessionsIpcService, useValue: { loadColumns } },
        { provide: SessionStateService, useValue: { sessionId } },
      ],
    });
    catalog = TestBed.inject(ColumnCatalogService);
  });

  it('loads a table once per session and shares the result', async () => {
    const [first, second] = await Promise.all([
      catalog.load('public', 'orders'),
      catalog.load('public', 'orders'),
    ]);
    await catalog.load('public', 'orders');

    expect(first).toEqual([id]);
    expect(second).toBe(first);
    expect(loadColumns).toHaveBeenCalledTimes(1);
    expect(loadColumns).toHaveBeenCalledWith('s1', 'public', 'orders');
  });

  it('keeps tables of different schemas apart', async () => {
    await catalog.load('public', 'orders');
    await catalog.load('sales', 'orders');

    expect(loadColumns).toHaveBeenCalledTimes(2);
  });

  it('starts over for a new session', async () => {
    await catalog.load('public', 'orders');
    sessionId.set('s2');
    await catalog.load('public', 'orders');

    expect(loadColumns).toHaveBeenCalledTimes(2);
    expect(loadColumns).toHaveBeenLastCalledWith('s2', 'public', 'orders');
  });

  it('does not remember a failure', async () => {
    loadColumns.mockRejectedValueOnce({ kind: 'connectionLost', message: 'gone' });

    await expect(catalog.load('public', 'orders')).rejects.toBeDefined();
    await expect(catalog.load('public', 'orders')).resolves.toEqual([id]);
    expect(loadColumns).toHaveBeenCalledTimes(2);
  });

  it('rejects without a session', async () => {
    sessionId.set(null);

    await expect(catalog.load('public', 'orders')).rejects.toBeDefined();
    expect(loadColumns).not.toHaveBeenCalled();
  });

  it('forgets everything when the schema changes', async () => {
    await catalog.load('public', 'orders');
    TestBed.inject(SchemaChangesService).notify();
    await catalog.load('public', 'orders');

    expect(loadColumns).toHaveBeenCalledTimes(2);
  });
});
