import { TableKind } from '@core/ipc/common/table-kind';

/** A table or view picked in the schema tree. */
export type TableSelection = {
  schema: string;
  table: string;
  kind: TableKind;
};
