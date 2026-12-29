import { TableKind } from '@core/ipc/common/table-kind';

/** Everything the Structure tab shows about one table or view (Rust `domain::TableStructure`). */
export type TableStructure = {
  schema: string;
  name: string;
  kind: TableKind;
  comment: string | null;
  /** In definition order. */
  columns: StructureColumn[];
  primaryKey: PrimaryKey | null;
  /** Every index, the primary key's and unique constraints' included. Sorted by name. */
  indexes: TableIndex[];
  /** Declared on this table. Sorted by name. */
  foreignKeys: ForeignKey[];
  /** Other tables' foreign keys that point here. Sorted by table, then name. */
  referencedBy: ForeignKey[];
  checks: CheckConstraint[];
  uniques: UniqueConstraint[];
  triggers: TableTrigger[];
  /** The `SELECT` of a view or materialized view; null for tables. */
  viewDefinition: string | null;
  /** SQL that recreates the relation, with its indexes, comments and triggers. */
  ddl: string;
};

/** Rust `domain::CheckConstraint`. */
export type CheckConstraint = {
  name: string;
  /** The condition as the server prints it, without `CHECK`. */
  expression: string;
};

/** How a column numbers itself (Rust `domain::ColumnIdentity`): PostgreSQL identity or MySQL `AUTO_INCREMENT`. */
export type ColumnIdentity = 'always' | 'byDefault' | 'autoIncrement';

/**
 * A foreign key seen from both ends (Rust `domain::ForeignKey`): `schema.table(columns)` references
 * `referencedSchema.referencedTable(referencedColumns)`.
 */
export type ForeignKey = {
  name: string;
  schema: string;
  table: string;
  columns: string[];
  referencedSchema: string;
  referencedTable: string;
  /** Paired with `columns` by position. */
  referencedColumns: string[];
  onUpdate: ReferentialAction;
  onDelete: ReferentialAction;
};

/** A column computed from others, `GENERATED ALWAYS AS (...)` (Rust `domain::GeneratedColumn`). */
export type GeneratedColumn = {
  expression: string;
  /** `STORED`; `false` is MySQL's `VIRTUAL`. */
  stored: boolean;
};

/** Rust `domain::PrimaryKey`. */
export type PrimaryKey = {
  /** The constraint name (`PRIMARY` in MySQL). */
  name: string;
  /** In key order. */
  columns: string[];
};

/** What a foreign key does when the referenced row changes (Rust `domain::ReferentialAction`). */
export type ReferentialAction = 'noAction' | 'restrict' | 'cascade' | 'setNull' | 'setDefault';

/** A column as the Structure tab shows it (Rust `domain::StructureColumn`). */
export type StructureColumn = {
  name: string;
  /** The full declared type, with length or precision (`varchar(40)`, `numeric(10,2)`). */
  dataType: string;
  nullable: boolean;
  /** The default as SQL (`'new'::character varying`, `now()`), or null when there is none. */
  default: string | null;
  comment: string | null;
  identity: ColumnIdentity | null;
  generated: GeneratedColumn | null;
  /** What the column is set to whenever its row is updated (MySQL `ON UPDATE CURRENT_TIMESTAMP`). */
  onUpdate: string | null;
  /**
   * The collation of a text column, unquoted: always in MySQL (`utf8mb4_0900_ai_ci`), in PostgreSQL only when it
   * is not the type's default (`C`).
   */
  collation: string | null;
  isPrimaryKey: boolean;
};

/** Rust `domain::TableIndex`. */
export type TableIndex = {
  name: string;
  /** Key columns in index order: a column or an expression (`lower(status)`), maybe ending in ` DESC`. */
  columns: string[];
  unique: boolean;
  primary: boolean;
  /** `btree`, `hash`, `gin` (PostgreSQL); `BTREE`, `FULLTEXT` (MySQL). */
  method: string;
  /** The `WHERE` of a partial index (PostgreSQL only). */
  predicate: string | null;
};

/** Rust `domain::TableTrigger`. */
export type TableTrigger = {
  name: string;
  timing: TriggerTiming;
  /** In insert, update, delete, truncate order. A MySQL trigger has exactly one. */
  events: TriggerEvent[];
  /** `FOR EACH ROW`; false is `FOR EACH STATEMENT` (PostgreSQL only). */
  forEachRow: boolean;
  /** The `CREATE TRIGGER` statement. */
  definition: string;
};

/** Rust `domain::TriggerEvent`. */
export type TriggerEvent = 'insert' | 'update' | 'delete' | 'truncate';

/** Rust `domain::TriggerTiming`. */
export type TriggerTiming = 'before' | 'after' | 'insteadOf';

/** Rust `domain::UniqueConstraint`. */
export type UniqueConstraint = {
  name: string;
  columns: string[];
};
