import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ImportOutcome } from './import-outcome';
import { ScanReport } from './scan-report';

/** Import Connections. Every method rejects with an `IpcError`. */
@Service()
export class ConnectionImportIpcService {
  /**
   * Looks for connections in TablePlus, DBeaver, DataGrip, `~/.pgpass` and `~/.my.cnf`. The backend keeps what it
   * found, passwords included, for `import`.
   */
  scan(): Promise<ScanReport> {
    return invokeCommand('scan_connection_imports');
  }

  /** Saves the connections of the last scan with these keys, in a group per source. */
  import(keys: readonly string[]): Promise<ImportOutcome> {
    return invokeCommand('import_connections', { keys });
  }
}
