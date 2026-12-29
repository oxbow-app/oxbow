import { Service, computed, inject, resource, signal } from '@angular/core';
import { RoutineInfo } from '@schema/ipc/schema-objects';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';

const NO_ROUTINES: ReadonlyMap<string, readonly RoutineInfo[]> = new Map();

/**
 * The functions and procedures of every schema, for Open Anything. Read the first time it is asked for and
 * kept until the session or the schema changes, so ⌘P does not ask the server again each time. A schema whose
 * objects cannot be read is left out; the others still show.
 */
@Service()
export class RoutineCatalogService {
  private readonly ipc = inject(SchemaObjectsIpcService);
  private readonly catalog = inject(SchemaCatalogService);
  private readonly sessionState = inject(SessionStateService);
  private readonly changes = inject(SchemaChangesService);
  private readonly wanted = signal(false);

  /** The schema names, kept while a reload of the structure brings the same ones. */
  private readonly schemaNames = computed(
    () => this.catalog.schemaTree()?.schemas.map((schema) => schema.name),
    { equal: sameNames },
  );

  private readonly loaded = resource({
    params: () => {
      const sessionId = this.sessionState.sessionId();
      const schemas = this.schemaNames();
      if (!this.wanted() || sessionId === null || schemas === undefined) {
        return undefined;
      }
      return { sessionId, schemas };
    },
    loader: async ({ params: { sessionId, schemas } }) => {
      const settled = await Promise.allSettled(
        schemas.map((schema) => this.ipc.loadSchemaObjects(sessionId, schema)),
      );
      const routines = new Map<string, readonly RoutineInfo[]>();
      settled.forEach((outcome, index) => {
        if (outcome.status === 'fulfilled' && outcome.value.routines.length > 0) {
          routines.set(schemas[index], outcome.value.routines);
        }
      });
      return routines;
    },
  });

  /** The routines by schema; empty until `want` was called and they loaded. */
  readonly routines = computed(() => (this.loaded.hasValue() ? this.loaded.value() : NO_ROUTINES));

  constructor() {
    // Reloading keeps the routines of the last load meanwhile, so Open Anything does not lose them.
    this.changes.onChange(() => this.loaded.reload());
  }

  /** Starts loading the routines, once. */
  want(): void {
    this.wanted.set(true);
  }
}

function sameNames(a: readonly string[] | undefined, b: readonly string[] | undefined): boolean {
  return a === b || (a !== undefined && b !== undefined && a.join('\u0000') === b.join('\u0000'));
}
