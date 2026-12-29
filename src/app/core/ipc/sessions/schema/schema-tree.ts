import { TableKind } from '@core/ipc/common/table-kind';

/** The browsable structure of a session (Rust `domain::SchemaTree`). Columns load on demand. */
export type SchemaTree = {
  schemas: SchemaNode[];
};

/** A PostgreSQL schema or a MySQL database (Rust `domain::SchemaNode`). */
export type SchemaNode = {
  name: string;
  tables: TableNode[];
};

/** A table or view in the schema tree (Rust `domain::TableNode`). */
export type TableNode = {
  name: string;
  kind: TableKind;
};
