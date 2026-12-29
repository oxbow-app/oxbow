import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { RoutineCatalogService } from './routine-catalog.service';

const tree = (): SchemaTree => ({ schemas: [{ name: 'public', tables: [] }] });

describe('RoutineCatalogService', () => {
  it('keeps the routines while they load again after a schema change', async () => {
    let finish!: () => void;
    const objects = (name: string) => ({ routines: [{ name }] });
    const loadSchemaObjects = vi
      .fn()
      .mockResolvedValueOnce(objects('total'))
      .mockImplementationOnce(
        () => new Promise((done) => (finish = () => done(objects('average')))),
      );
    const schemaTree = signal<SchemaTree | undefined>(tree());
    TestBed.configureTestingModule({
      providers: [
        { provide: SchemaObjectsIpcService, useValue: { loadSchemaObjects } },
        { provide: SchemaCatalogService, useValue: { schemaTree } },
        { provide: SessionStateService, useValue: { sessionId: signal('s1') } },
      ],
    });
    const catalog = TestBed.inject(RoutineCatalogService);
    const names = () =>
      catalog
        .routines()
        .get('public')
        ?.map((routine) => routine.name);
    catalog.want();
    await vi.waitFor(() => expect(names()).toEqual(['total']));

    TestBed.inject(SchemaChangesService).notify();
    // The structure reloads too: same schemas, a new tree.
    schemaTree.set(tree());
    await vi.waitFor(() => {
      TestBed.tick();
      expect(loadSchemaObjects).toHaveBeenCalledTimes(2);
    });
    expect(names()).toEqual(['total']);

    finish();
    await vi.waitFor(() => expect(names()).toEqual(['average']));
  });
});
