import { Cell } from '@core/ipc/common/cell';

/**
 * A statement `apply_edits` would run for one pending change (Rust `services::EditPreview`): `sql` with
 * placeholders and its `params`, as sent to the server, and `rendered`, the same SQL with the values written
 * inline as literals, for display only.
 */
export type EditPreview = {
  sql: string;
  params: Cell[];
  rendered: string;
};
