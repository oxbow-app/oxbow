/** A column of a result set or a table (Rust `domain::ColumnMeta`). */
export type ColumnMeta = {
  name: string;
  /** The engine's own type name (`int4`, `varchar`, `timestamptz`). */
  typeName: string;
  /** `null` when the engine does not report nullability (most query results). */
  nullable: boolean | null;
  isPrimaryKey: boolean;
};
