import { Signal, computed, inject, resource } from '@angular/core';
import { TableReferences } from '@results/grid/references/models/table-references';
import { SessionStateService } from '@session/session-state.service';
import { StructureIpcService } from '@structure/ipc/structure-ipc.service';
import { TableViewsService } from '@structure/table-views.service';
import { TableTab } from '@tabs/models/workspace-tab';

/**
 * The foreign keys around a table tab's table, for the grid's Open Referenced Row, Show Referencing Rows and
 * peek, read from its structure. Loaded again when the session changes or a schema change touches the table;
 * `null` until loaded or when reading it failed (the grid then offers none of them). Call in an injection
 * context.
 */
export function tableReferencesResource(tab: Signal<TableTab>): Signal<TableReferences | null> {
  const ipc = inject(StructureIpcService);
  const sessionState = inject(SessionStateService);
  const views = inject(TableViewsService);
  const load = resource({
    params: () => {
      const sessionId = sessionState.sessionId();
      if (sessionId === null) {
        return undefined;
      }
      const { schema, table } = tab().table;
      return { sessionId, schema: schema ?? '', table, revision: views.revision(tab().id) };
    },
    loader: ({ params }) => ipc.loadTableStructure(params.sessionId, params.schema, params.table),
  });
  return computed(() => {
    if (!load.hasValue()) {
      return null;
    }
    const structure = load.value();
    const { schema, table } = tab().table;
    return {
      schema: schema ?? '',
      table,
      outgoing: structure.foreignKeys,
      incoming: structure.referencedBy,
    };
  });
}
