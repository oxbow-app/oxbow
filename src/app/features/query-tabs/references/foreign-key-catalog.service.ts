import { Service, inject } from '@angular/core';
import { TableReferences } from '@results/grid/references/models/table-references';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { StructureIpcService } from '@structure/ipc/structure-ipc.service';

/**
 * The foreign keys around the tables query results read, for the grid's foreign key menus and peek. Loaded the
 * first time a result reads a table and kept until the session or the schema changes (`SchemaChangesService`),
 * so running a query again reads no catalog. Every query tab shares one cache; callers asking at once share the
 * load, and a failed load is not remembered.
 */
@Service()
export class ForeignKeyCatalogService {
  private readonly ipc = inject(StructureIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly changes = inject(SchemaChangesService);

  /** The session and schema generation the cache holds keys of. */
  private cachedFor: string | null = null;
  private cache = new Map<string, Promise<TableReferences>>();

  load(schema: string, table: string): Promise<TableReferences> {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null) {
      return Promise.reject(new Error('Not connected'));
    }
    const cacheFor = `${sessionId}\u0000${this.changes.generation()}`;
    if (cacheFor !== this.cachedFor) {
      this.cachedFor = cacheFor;
      this.cache = new Map();
    }
    const key = `${schema}\u0000${table}`;
    const cached = this.cache.get(key);
    if (cached) {
      return cached;
    }
    const loading = this.ipc.loadTableStructure(sessionId, schema, table).then((structure) => ({
      schema,
      table,
      outgoing: structure.foreignKeys,
      incoming: structure.referencedBy,
    }));
    this.cache.set(key, loading);
    loading.catch(() => {
      if (this.cache.get(key) === loading) {
        this.cache.delete(key);
      }
    });
    return loading;
  }
}
