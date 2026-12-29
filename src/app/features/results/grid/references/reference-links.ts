import { ColumnSource } from '@core/ipc/sessions/run/column-source';
import { ForeignKey } from '@structure/ipc/table-structure';
import {
  LinkColumn,
  ReferenceLink,
  ReferenceLinks,
} from '@results/grid/references/models/row-references';
import { TableReferences } from '@results/grid/references/models/table-references';

/**
 * Places the foreign keys of the tables the grid's columns come from on those columns. `sources` says which
 * table column each grid column reads (`null` for a computed value). A key is kept only when the grid holds
 * every one of its columns on this side, so a composite key needs all its columns in the result.
 */
export function referenceLinks(
  sources: readonly (ColumnSource | null)[],
  tables: readonly TableReferences[],
): ReferenceLinks {
  const outgoing: ReferenceLink[] = [];
  const incoming: ReferenceLink[] = [];
  for (const table of tables) {
    const colOf = (column: string) =>
      sources.findIndex(
        (source) =>
          source !== null &&
          source.schema === table.schema &&
          source.table === table.table &&
          source.column === column,
      );
    for (const fk of table.outgoing) {
      const link = placed(fk.columns, fk.referencedColumns, colOf, {
        table: { schema: fk.referencedSchema, table: fk.referencedTable },
        columns: fk.columns,
      });
      if (link !== null) {
        outgoing.push(link);
      }
    }
    for (const fk of table.incoming) {
      const link = placed(fk.referencedColumns, fk.columns, colOf, incomingTarget(fk));
      if (link !== null) {
        incoming.push(link);
      }
    }
  }
  return { outgoing, incoming };
}

/** The table whose rows point here, named by the key's own columns. */
function incomingTarget(fk: ForeignKey): Omit<ReferenceLink, 'key'> {
  return { table: { schema: fk.schema, table: fk.table }, columns: fk.columns };
}

/** The link with its key on the grid's columns: `here` found in the grid, each paired with `there`. */
function placed(
  here: readonly string[],
  there: readonly string[],
  colOf: (column: string) => number,
  target: Omit<ReferenceLink, 'key'>,
): ReferenceLink | null {
  const key: LinkColumn[] = [];
  for (const [index, column] of here.entries()) {
    const col = colOf(column);
    if (col < 0 || there[index] === undefined) {
      return null;
    }
    key.push({ col, column: there[index] });
  }
  return { ...target, key };
}
