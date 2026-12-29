import { Signal, computed, inject, resource } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { ColumnSource } from '@core/ipc/sessions/run/column-source';
import { RowReferences } from '@results/grid/references/models/row-references';
import { TableReferences } from '@results/grid/references/models/table-references';
import { referenceLinks } from '@results/grid/references/reference-links';
import { SchemaChangesService } from '@session/schema-changes.service';
import { ForeignKeyCatalogService } from '@query-tabs/references/foreign-key-catalog.service';
import { ReferencedRowsService } from '@table-tabs/references/referenced-rows.service';

/**
 * The foreign keys around a query result's rows, placed on its columns by the table column each one reads, so
 * a join follows the keys of every table in it. `null` while the result reads no table or the keys are still
 * loading; a table whose keys fail to load is left out. Call in an injection context.
 */
export function resultReferencesResource(run: Signal<QueryRun>): Signal<RowReferences | null> {
  const catalog = inject(ForeignKeyCatalogService);
  const changes = inject(SchemaChangesService);
  const referencedRows = inject(ReferencedRowsService);
  const sources = computed(() => run().columnSources());
  const tables = resource({
    params: () => {
      const read = sourceTables(sources());
      return read.length === 0 ? undefined : { read, generation: changes.generation() };
    },
    loader: async ({ params }) => {
      const loaded = await Promise.all(
        params.read.map(({ schema, table }) => catalog.load(schema, table).catch(() => null)),
      );
      return loaded.filter((keys): keys is TableReferences => keys !== null);
    },
  });
  return computed(() => {
    if (!tables.hasValue()) {
      return null;
    }
    const links = referenceLinks(sources(), tables.value());
    if (links.outgoing.length === 0 && links.incoming.length === 0) {
      return null;
    }
    return { ...links, loadRow: (request) => referencedRows.peek(request) };
  });
}

/** Each table the columns read, once. */
function sourceTables(
  sources: readonly (ColumnSource | null)[],
): { schema: string; table: string }[] {
  const seen = new Map<string, { schema: string; table: string }>();
  for (const source of sources) {
    if (source !== null) {
      seen.set(`${source.schema}\u0000${source.table}`, {
        schema: source.schema,
        table: source.table,
      });
    }
  }
  return [...seen.values()];
}
