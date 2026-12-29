import { EditPreview } from '@row-edits/ipc/edit-preview';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { PendingChange } from '@row-edits/ipc/pending-change';

/**
 * Where the grid gets the SQL its pending edits would run (the table tab's `TableSession.previewEdits`), and
 * the engine whose highlighting shows it. A grid without one offers no View SQL or Preview SQL.
 */
export type SqlPreviewSource = {
  engine: EngineKind;
  preview(changes: PendingChange[]): Promise<EditPreview[]>;
};
