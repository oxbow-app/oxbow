import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { QueryFolder } from './query-folder';
import { SavedQuery } from './saved-query';

/** The saved queries of each connection, and their folders. Every promise rejects with an `IpcError`. */
@Service()
export class SavedQueriesIpcService {
  /** The connection's queries, in the order they were first saved. */
  list(connectionId: string): Promise<SavedQuery[]> {
    return invokeCommand('list_saved_queries', { connectionId });
  }

  /**
   * Saves a new query (no `id`, in `folderId` when given) or replaces an existing one's name and SQL, keeping its
   * folder; resolves with what was stored.
   */
  save(query: {
    connectionId: string;
    id?: string;
    name: string;
    sql: string;
    folderId?: string | null;
  }): Promise<SavedQuery> {
    return invokeCommand('save_query', {
      connectionId: query.connectionId,
      id: query.id ?? null,
      name: query.name,
      sql: query.sql,
      folderId: query.folderId ?? null,
    });
  }

  rename(connectionId: string, id: string, name: string): Promise<SavedQuery> {
    return invokeCommand('rename_query', { connectionId, id, name });
  }

  /** Deletes the query; one that is already gone is fine. */
  delete(connectionId: string, id: string): Promise<void> {
    return invokeCommand('delete_query', { connectionId, id });
  }

  /** Puts the query in folder `folderId`, or leaves it loose with null. */
  move(connectionId: string, id: string, folderId: string | null): Promise<SavedQuery> {
    return invokeCommand('move_query', { connectionId, id, folderId });
  }

  /** The connection's folders, in the order they were created. */
  listFolders(connectionId: string): Promise<QueryFolder[]> {
    return invokeCommand('list_query_folders', { connectionId });
  }

  createFolder(connectionId: string, name: string): Promise<QueryFolder> {
    return invokeCommand('create_query_folder', { connectionId, name });
  }

  renameFolder(connectionId: string, id: string, name: string): Promise<QueryFolder> {
    return invokeCommand('rename_query_folder', { connectionId, id, name });
  }

  setFolderCollapsed(connectionId: string, id: string, collapsed: boolean): Promise<void> {
    return invokeCommand('set_query_folder_collapsed', { connectionId, id, collapsed });
  }

  /** The user's own order of the folders and queries, by id; empty until one is saved. It can miss or outlive some. */
  loadOrder(connectionId: string): Promise<string[]> {
    return invokeCommand('load_query_order', { connectionId });
  }

  saveOrder(connectionId: string, order: readonly string[]): Promise<void> {
    return invokeCommand('save_query_order', { connectionId, order });
  }

  /** Deletes the folder; its queries stay, loose. One that is already gone is fine. */
  deleteFolder(connectionId: string, id: string): Promise<void> {
    return invokeCommand('delete_query_folder', { connectionId, id });
  }
}
