import {
  ForeignKey,
  PrimaryKey,
  StructureColumn,
  TableIndex,
} from '@structure/ipc/table-structure';
import { TableKind } from '@core/ipc/common/table-kind';

/** Every table and view of a schema and the foreign keys between them (Rust `domain::SchemaDiagram`). */
export type SchemaDiagram = {
  schema: string;
  /** Sorted by name. */
  tables: DiagramTable[];
  /** Declared on the schema's tables, also those pointing at another schema. Sorted by table, then name. */
  foreignKeys: ForeignKey[];
};

/** One table or view of a schema diagram (Rust `domain::DiagramTable`). */
export type DiagramTable = {
  name: string;
  kind: TableKind;
  comment: string | null;
  /** In definition order. */
  columns: StructureColumn[];
  primaryKey: PrimaryKey | null;
  /** Every index, the primary key's included. Sorted by name. */
  indexes: TableIndex[];
};
