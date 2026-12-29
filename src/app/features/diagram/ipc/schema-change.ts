import { ReferentialAction } from '@structure/ipc/table-structure';

/**
 * One change to the structure of a schema (Rust `ddl::SchemaChange`). Tables are named without their schema:
 * every change of a batch applies to the schema the diagram shows.
 */
export type SchemaChange =
  /** `primaryKey` lists the key columns in key order; empty for a table without one. */
  | { kind: 'createTable'; table: string; columns: ColumnDef[]; primaryKey: string[] }
  | { kind: 'renameTable'; table: string; newName: string }
  | { kind: 'dropTable'; table: string }
  /** Sets the table's comment; null removes it. */
  | { kind: 'setTableComment'; table: string; comment: string | null }
  | { kind: 'addColumn'; table: string; column: ColumnDef }
  | { kind: 'renameColumn'; table: string; column: string; newName: string }
  | { kind: 'dropColumn'; table: string; column: string }
  /** Changes the type, nullability or default of `before.name`; the name stays (renaming is `renameColumn`). */
  | { kind: 'alterColumn'; table: string; before: ColumnDef; after: ColumnDef }
  /** `name` null: `<table>_<columns>_fkey`. `referencedColumns` pair with `columns` by position. */
  | {
      kind: 'addForeignKey';
      table: string;
      name: string | null;
      columns: string[];
      referencedTable: string;
      referencedColumns: string[];
      onUpdate: ReferentialAction;
      onDelete: ReferentialAction;
    }
  | { kind: 'dropForeignKey'; table: string; name: string }
  /** `name` null: `<table>_<columns>_idx`, or `_key` when unique. */
  | { kind: 'createIndex'; table: string; name: string | null; columns: string[]; unique: boolean }
  | { kind: 'dropIndex'; table: string; name: string };

/**
 * A column as a schema change defines it (Rust `ddl::ColumnDef`). `dataType` and `default` are SQL as the user
 * writes them (`varchar(40)`, `now()`, `'new'`). MySQL's `MODIFY COLUMN` restates the whole column and
 * PostgreSQL's `TYPE` resets the collation, so `onUpdate` and `collation` carry what the diagram does not edit,
 * to keep it. `autoIncrement` is MySQL's `AUTO_INCREMENT` or a PostgreSQL identity.
 */
export type ColumnDef = {
  name: string;
  dataType: string;
  nullable: boolean;
  default: string | null;
  autoIncrement: boolean;
  onUpdate: string | null;
  comment: string | null;
  /** Unquoted; left out of the SQL when the type takes none. */
  collation: string | null;
};
