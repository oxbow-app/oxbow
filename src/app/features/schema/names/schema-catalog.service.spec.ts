import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { SchemaCatalogService } from './schema-catalog.service';

const tree = (...tables: string[]): SchemaTree => ({
  schemas: [{ name: 'public', tables: tables.map((name) => ({ name, kind: 'table' })) }],
});

describe('SchemaCatalogService', () => {
  it('keeps the names of the last load while the schema loads again after a change', async () => {
    let finish!: (loaded: SchemaTree) => void;
    const loadSchema = vi
      .fn()
      .mockResolvedValueOnce(tree('orders'))
      .mockImplementationOnce(() => new Promise<SchemaTree>((done) => (finish = done)));
    TestBed.configureTestingModule({
      providers: [
        { provide: SessionsIpcService, useValue: { loadSchema } },
        {
          provide: SessionStateService,
          useValue: { sessionId: signal('s1'), connection: signal(null) },
        },
      ],
    });
    const catalog = TestBed.inject(SchemaCatalogService);
    await vi.waitFor(() => expect(catalog.schemaTree()).toEqual(tree('orders')));

    TestBed.inject(SchemaChangesService).notify();
    await vi.waitFor(() => {
      TestBed.tick();
      expect(loadSchema).toHaveBeenCalledTimes(2);
    });
    expect(catalog.schemaTree()).toEqual(tree('orders'));
    expect(catalog.names()).toBeDefined();

    finish(tree('orders', 'customers'));
    await vi.waitFor(() => expect(catalog.schemaTree()).toEqual(tree('orders', 'customers')));
    expect(loadSchema).toHaveBeenCalledTimes(2);
  });
});
