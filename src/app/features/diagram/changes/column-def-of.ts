import { ColumnDef } from '@diagram/ipc/schema-change';
import { StructureColumn } from '@structure/ipc/table-structure';

/**
 * A column as the diagram shows it, as a schema change describes it. What the inspector does not edit (an
 * identity or `AUTO_INCREMENT`, `ON UPDATE`, the collation) comes along, so MySQL's `MODIFY COLUMN` and
 * PostgreSQL's `TYPE` keep it.
 */
export function columnDefOf(column: StructureColumn): ColumnDef {
  return {
    name: column.name,
    dataType: column.dataType,
    nullable: column.nullable,
    default: column.default,
    autoIncrement: column.identity !== null,
    onUpdate: column.onUpdate,
    comment: column.comment,
    collation: column.collation,
  };
}
