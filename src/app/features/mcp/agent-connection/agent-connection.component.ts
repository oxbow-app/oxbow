import { Component, computed, inject, input, signal } from '@angular/core';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { AppIpcService } from '@core/ipc/app/app-ipc.service';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { AgentSharingComponent } from '@mcp/sharing/agent-sharing/agent-sharing.component';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { injectMcpActivityFeed } from '@mcp/activity/inject-mcp-activity-feed';
import { McpAccessService } from '@mcp/mcp-access.service';
import { McpActivityListComponent } from '@mcp/activity/mcp-activity-list/mcp-activity-list.component';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { SwitchComponent } from '@shared/switch/switch.component';

/**
 * The Agent Activity tab's content, for one connection: the Agents switch, what agents may do on it, changed in
 * place (`AgentSharingComponent`, the same form as Settings › Agents, which stays the place for the apps), and
 * the calls agents made on it, live.
 */
@Component({
  selector: 'app-agent-connection',
  imports: [
    AgentSharingComponent,
    ButtonComponent,
    ConfirmSheetComponent,
    ErrorMessageComponent,
    McpActivityListComponent,
    SwitchComponent,
  ],
  templateUrl: './agent-connection.component.html',
  styleUrl: './agent-connection.component.css',
})
export class AgentConnectionComponent {
  private readonly access = inject(McpAccessService);
  private readonly ipc = inject(McpIpcService);
  /** Clearing removes this connection's calls from the log for good, so it asks first. */
  private readonly confirmingClear = signal(false);
  private readonly app = inject(AppIpcService);

  readonly connectionId = input.required<string>();

  private readonly row = computed(() => this.access.rowOf(this.connectionId()));

  private readonly engines = computed(() => {
    const row = this.row();
    return new Map<string, EngineKind>(row ? [[row.id, row.engine]] : []);
  });
  private readonly feed = injectMcpActivityFeed(this.connectionId, this.engines);
  private readonly activity = this.feed.items;
  /** Until the log is read once the list is not known to be empty, so the tab shows neither. */
  private readonly loaded = this.feed.loaded;

  /** The server switch, for every connection: off, every agent call is refused with how to turn it on. */
  private setEnabled(event: Event): Promise<boolean> {
    return this.access.setEnabled((event.target as HTMLInputElement).checked);
  }

  private openSettings(): Promise<void> {
    return this.app.openSettings('mcp');
  }

  /** Clears this connection's calls; the other connections keep theirs. */
  private async clearActivity(): Promise<void> {
    this.confirmingClear.set(false);
    try {
      await this.ipc.clearActivity(this.connectionId());
      this.feed.clear();
    } catch (error) {
      this.access.actionError.set(describeIpcError(toIpcError(error)));
    }
  }
}
