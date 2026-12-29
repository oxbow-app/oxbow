import { Service, inject } from '@angular/core';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';

/**
 * The columns the SQL editor autocompletes, loaded the first time a table needs them and kept until the
 * session or the schema changes (`SchemaChangesService`). Every query tab shares one cache, and a failed load
 * is not remembered, so the next keystroke tries again.
 */
@Service()
export class ColumnCatalogService {
  private readonly ipc = inject(SessionsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly changes = inject(SchemaChangesService);

  /** The session and schema generation the cache holds columns of. */
  private cachedFor: string | null = null;
  private cache = new Map<string, Promise<readonly ColumnMeta[]>>();

  /** The loader to hand to the editor. */
  readonly load: SqlColumnLoader = (schema, table) => {
    const sessionId = this.sessionState.sessionId();
    if (sessionId === null) {
      return Promise.reject(new Error('No open session'));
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
    const loading = this.ipc.loadColumns(sessionId, schema, table);
    this.cache.set(key, loading);
    loading.catch(() => {
      if (this.cache.get(key) === loading) {
        this.cache.delete(key);
      }
    });
    return loading;
  };
}
