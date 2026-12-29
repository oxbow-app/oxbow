import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { TableStructure } from './table-structure';

/** Table structure for the Structure view. Every promise rejects with an `IpcError`. */
@Service()
export class StructureIpcService {
  /**
   * Columns, keys, indexes, foreign keys in both directions, constraints, triggers and DDL of one table or
   * view. A relation that does not exist rejects with a `query` error.
   */
  loadTableStructure(sessionId: string, schema: string, table: string): Promise<TableStructure> {
    return invokeCommand('load_table_structure', { sessionId, schema, table });
  }
}
