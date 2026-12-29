import { LabelSegment } from './label-segment';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { TableKind } from '@core/ipc/common/table-kind';

/** What every row of the tree has. `expanded` already folds in the filter's auto-expansion. */
export type TreeNodeBase = {
  id: string;
  label: string;
  segments: LabelSegment[];
  depth: number;
  expandable: boolean;
  expanded: boolean;
  children: TreeNode[];
};

/** A column under a table. */
export type ColumnItem = TreeNodeBase & {
  type: 'column';
  column: ColumnMeta;
  /** "varchar", or "varchar, not null" when the engine says the column is required. */
  typeLabel: string;
};

/**
 * A schema (PostgreSQL) or database (MySQL) inside the Tables or Views section, when the database has
 * several. `count` is the members it shows in that section.
 */
export type SchemaItem = TreeNodeBase & {
  type: 'schema';
  count: number;
};

/** The placeholder row under a table while its columns load or after they failed to. */
export type StatusItem = TreeNodeBase & {
  type: 'status';
  status: 'loading' | 'error';
  /** The table to retry. */
  tableId: string;
};

/** A table or view. `columnCount` is known once its columns have loaded. */
export type TableItem = TreeNodeBase & {
  type: 'table';
  schema: string;
  table: string;
  kind: TableKind;
  columnCount: number | undefined;
};

/** One row of a schema section's tree, as the template draws it. */
export type TreeNode = SchemaItem | TableItem | ColumnItem | StatusItem;
