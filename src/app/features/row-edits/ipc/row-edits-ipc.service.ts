import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { TableRef } from '@core/ipc/common/table-ref';
import { ApplyEditsResult } from './apply-edits-result';
import { EditPreview } from './edit-preview';
import { PendingChange } from './pending-change';

/** Grid edits sent to a table on an open session. Every promise rejects with an `IpcError`. */
@Service()
export class RowEditsIpcService {
  /**
   * Applies grid edits in one transaction. Any failure, or an update/delete that does not affect exactly
   * one row, rolls everything back and rejects with the failing change's `index`.
   */
  applyEdits(
    sessionId: string,
    table: TableRef,
    changes: PendingChange[],
  ): Promise<ApplyEditsResult> {
    return invokeCommand('apply_edits', { sessionId, table, changes });
  }

  /**
   * The statements `applyEdits` would run for these changes, in order, each also rendered with its values
   * inline. Nothing reaches the database. Rejects with the invalid change's `index`, like `applyEdits`.
   */
  previewEdits(
    sessionId: string,
    table: TableRef,
    changes: PendingChange[],
  ): Promise<EditPreview[]> {
    return invokeCommand('preview_edits', { sessionId, table, changes });
  }
}
