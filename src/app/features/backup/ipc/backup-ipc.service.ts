import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { BackupProgress } from './backup-progress';
import { BackupRecord } from './backup-record';
import { BackupRequest, RestoreRequest } from './backup-requests';
import { BackupSummary } from './backup-summary';
import { RestoreProgress, RestoreSummary } from './restore-result';

/** Backup and Restore. Every promise rejects with an `IpcError`. */
@Service()
export class BackupIpcService {
  /** `Documents/Oxbow Backups/<connection>`: where the session's connection keeps its backups by default. */
  defaultFolder(sessionId: string): Promise<string> {
    return invokeCommand('default_backup_folder', { sessionId });
  }

  /** The schemas of `database` (the session's own when null), for backing one up on its own. */
  schemas(sessionId: string, database: string | null): Promise<string[]> {
    return invokeCommand('list_backup_schemas', { sessionId, database });
  }

  /**
   * Writes the backup, from one consistent moment, on a connection of its own. `onProgress` hears the table
   * being read; `stop` with the same `jobId` ends it with `backupStopped` and leaves no file.
   */
  backup(
    request: BackupRequest,
    onProgress: (progress: BackupProgress) => void = () => undefined,
  ): Promise<BackupSummary> {
    const channel = new Channel<BackupProgress>();
    channel.onmessage = onProgress;
    return invokeCommand('backup_database', { ...request, onEvent: channel });
  }

  /** The backups Oxbow made of the session's connection that are still on disk, newest first. */
  list(sessionId: string): Promise<BackupRecord[]> {
    return invokeCommand('list_backups', { sessionId });
  }

  /**
   * Runs the script into an empty or new database. Rejects with `restoreFailed` or `restoreStopped`, which
   * say whether anything was kept. `onProgress` hears how much of the file was read.
   */
  restore(
    request: RestoreRequest,
    onProgress: (progress: RestoreProgress) => void = () => undefined,
  ): Promise<RestoreSummary> {
    const channel = new Channel<RestoreProgress>();
    channel.onmessage = onProgress;
    return invokeCommand('restore_backup', { ...request, onEvent: channel });
  }

  /** Stops the backup or restore started with `jobId`, if it still runs. */
  stop(jobId: string): Promise<void> {
    return invokeCommand('stop_backup_job', { jobId });
  }

  /** Shows the backup file in the system's file manager. */
  reveal(path: string): Promise<void> {
    return invokeCommand('reveal_backup', { path });
  }
}
