import { Service, computed, inject, resource } from '@angular/core';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { toSchemaNames } from './to-schema-names';

/**
 * The table names the SQL editor autocompletes (and links on ⌘-click), loaded per session and again when the
 * schema changes (`SchemaChangesService`), shared by every query tab and Open Anything.
 */
@Service()
export class SchemaCatalogService {
  private readonly ipc = inject(SessionsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly changes = inject(SchemaChangesService);

  private readonly tree = resource({
    params: () => this.sessionState.sessionId() ?? undefined,
    loader: ({ params: sessionId }) => this.ipc.loadSchema(sessionId),
  });

  constructor() {
    // Reloading keeps the names of the last load meanwhile, so the editors neither lose their tables nor
    // configure their language twice.
    this.changes.onChange(() => this.tree.reload());
  }

  private readonly defaultSchema = computed(() => {
    const connection = this.sessionState.connection();
    if (connection === null) {
      return null;
    }
    return ENGINE_TRAITS[connection.engine].defaultSchema(connection.database);
  });

  /** The tables and views of each schema; undefined until loaded, or when the schema could not be read. */
  readonly schemaTree = computed(() => (this.tree.hasValue() ? this.tree.value() : undefined));

  /** Undefined until the schema loaded, or when it could not be read (the editor then offers keywords only). */
  readonly names = computed<SqlSchemaNames | undefined>(() =>
    this.tree.hasValue() ? toSchemaNames(this.tree.value(), this.defaultSchema()) : undefined,
  );
}
