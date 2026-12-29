import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { AdminOptions } from './admin-options';
import { DatabaseChange, UserChange } from './admin-changes';
import { UserGrant } from './grant-scope';
import { ProcessList } from './process-list';
import { ServerUser, UserRef } from './server-user';

/**
 * Server administration: the server's sessions, its databases and users. Every promise rejects with an
 * `IpcError`. The Processes and Users tabs work on a session of their own (`openSession`), so a long statement
 * in the editor never holds them up.
 */
@Service()
export class ServerAdminIpcService {
  /** Opens a session beside `sessionId` (same connection and database); close it with `SessionsIpcService`. */
  openSession(sessionId: string): Promise<string> {
    return invokeCommand('open_admin_session', { sessionId });
  }

  options(sessionId: string): Promise<AdminOptions> {
    return invokeCommand('admin_options', { sessionId });
  }

  listProcesses(sessionId: string): Promise<ProcessList> {
    return invokeCommand('list_server_processes', { sessionId });
  }

  /** Stops the statement server session `processId` runs; it stays connected. */
  cancelQuery(sessionId: string, processId: number): Promise<void> {
    return invokeCommand('cancel_server_query', { sessionId, processId });
  }

  /** Ends server session `processId`; its open transaction rolls back. */
  killSession(sessionId: string, processId: number): Promise<void> {
    return invokeCommand('kill_server_session', { sessionId, processId });
  }

  previewDatabaseChange(sessionId: string, change: DatabaseChange): Promise<string[]> {
    return invokeCommand('preview_database_change', { sessionId, change });
  }

  applyDatabaseChange(sessionId: string, change: DatabaseChange): Promise<void> {
    return invokeCommand('apply_database_change', { sessionId, change });
  }

  listUsers(sessionId: string): Promise<ServerUser[]> {
    return invokeCommand('list_server_users', { sessionId });
  }

  listGrants(sessionId: string, user: UserRef): Promise<UserGrant[]> {
    return invokeCommand('list_user_grants', { sessionId, user });
  }

  /** The statements `applyUserChange` would run, with the password hidden. */
  previewUserChange(sessionId: string, change: UserChange): Promise<string[]> {
    return invokeCommand('preview_user_change', { sessionId, change });
  }

  applyUserChange(sessionId: string, change: UserChange): Promise<void> {
    return invokeCommand('apply_user_change', { sessionId, change });
  }
}
