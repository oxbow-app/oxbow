import { GridValue } from '@shared/cells/grid-value';
import { RowEdits } from '@row-edits/models/edit-state';

/** What the grid hands one row component; the references stay the same while the row does not change. */
export type GridViewRow = {
  values: readonly GridValue[];
  edits: RowEdits | undefined;
  label: string;
  state: GridRowState;
};

/** A row's pending state: unchanged (its cells may still be edited), marked for delete, or new. */
export type GridRowState = 'clean' | 'deleted' | 'inserted';
