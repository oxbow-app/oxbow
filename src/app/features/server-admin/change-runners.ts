import { DatabaseChange, UserChange } from '@server-admin/ipc/admin-changes';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';

/** How one kind of administration change is previewed and applied. */
export type ChangeRunner<C> = {
  /** The change as the preview gets it: without anything secret, which the preview hides anyway. */
  forPreview(change: C): C;
  preview(ipc: ServerAdminIpcService, sessionId: string, change: C): Promise<string[]>;
  apply(ipc: ServerAdminIpcService, sessionId: string, change: C): Promise<void>;
};

/** What a password becomes before a preview, so typing one never sends it to build the preview. */
const HIDDEN = '********';

export const USER_CHANGES: ChangeRunner<UserChange> = {
  forPreview: (change) =>
    change.kind === 'create' || change.kind === 'setPassword'
      ? { ...change, password: HIDDEN }
      : change,
  preview: (ipc, sessionId, change) => ipc.previewUserChange(sessionId, change),
  apply: (ipc, sessionId, change) => ipc.applyUserChange(sessionId, change),
};

export const DATABASE_CHANGES: ChangeRunner<DatabaseChange> = {
  forPreview: (change) => change,
  preview: (ipc, sessionId, change) => ipc.previewDatabaseChange(sessionId, change),
  apply: (ipc, sessionId, change) => ipc.applyDatabaseChange(sessionId, change),
};
