import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { OpenTabs } from './open-tabs';

/** The tabs each connection had open, to reopen them. Every promise rejects with an `IpcError`. */
@Service()
export class OpenTabsIpcService {
  /** The tabs the connection had open when they were last saved; none when nothing was saved. */
  loadOpenTabs(connectionId: string): Promise<OpenTabs> {
    return invokeCommand('load_open_tabs', { connectionId });
  }

  /** Remembers the connection's open tabs, replacing the previous layout. */
  saveOpenTabs(connectionId: string, tabs: OpenTabs): Promise<void> {
    return invokeCommand('save_open_tabs', { connectionId, tabs });
  }
}
