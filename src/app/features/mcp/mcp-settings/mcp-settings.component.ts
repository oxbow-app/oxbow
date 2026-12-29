import { Component, computed, inject, input, output } from '@angular/core';
import { LucideCircleCheck, LucideTriangleAlert } from '@lucide/angular';
import { AgentSharingComponent } from '@mcp/sharing/agent-sharing/agent-sharing.component';
import { McpAccessService } from '@mcp/mcp-access.service';
import { McpActivityComponent } from '@mcp/activity/mcp-activity/mcp-activity.component';
import { McpInstallComponent } from '@mcp/mcp-install/mcp-install.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';
import { SwitchComponent } from '@shared/switch/switch.component';
import { PLATFORM } from '@shared/platform/platform.token';
import { thisComputer } from '@shared/platform/this-computer';

/** An Agents page of Settings: Apps, Activity, or one connection (`connection:<id>`). */
export type AgentsPage = 'apps' | 'activity' | `connection:${string}`;

/**
 * One Agents page of the Settings window, picked in its sidebar: Apps (the server switch and the registration in
 * agent apps, `McpInstallComponent`), Activity (what agents asked for, `McpActivityComponent`) or a connection's
 * (`AgentSharingComponent`). The window provides `McpAccessService`, which its sidebar reads too.
 */
@Component({
  selector: 'app-mcp-settings',
  imports: [
    AgentSharingComponent,
    ErrorMessageComponent,
    McpActivityComponent,
    McpInstallComponent,
    SwitchComponent,
    LucideCircleCheck,
    LucideTriangleAlert,
  ],
  templateUrl: './mcp-settings.component.html',
  styleUrl: './mcp-settings.component.css',
})
export class McpSettingsComponent {
  private readonly access = inject(McpAccessService);
  /** Remote connections are "not on this Mac" ("this computer" on Windows and Linux). */
  private readonly thisComputer = thisComputer(inject(PLATFORM));
  private readonly engineLabels = ENGINE_LABELS;

  readonly page = input.required<AgentsPage>();
  /** Another page asked for from this one ("Turn Them On in Apps"). */
  readonly navigate = output<AgentsPage>();

  private readonly status = this.access.status;
  private readonly enabled = this.access.enabled;
  private readonly connections = this.access.connections;
  private readonly loadError = this.access.loadError;
  /** The last failed action (a switch, a popup); cleared by the next success. */
  private readonly actionError = this.access.actionError;

  private readonly selectedRow = computed(() => {
    const page = this.page();
    return page.startsWith('connection:')
      ? this.access.rowOf(page.slice('connection:'.length))
      : undefined;
  });

  private readonly serverLine = computed(() => {
    const status = this.status();
    if (!status?.enabled) {
      return 'Off. Turn it on to let agents connect.';
    }
    if (status.clients.length === 0) {
      return 'On. No app is connected right now.';
    }
    return `On. Connected: ${status.clients.join(', ')}.`;
  });

  /**
   * Turns the server to where the switch now is. Not `!enabled()`: that is the last answer, so a second click
   * before it arrives would send the same value again and the switch would end up the other way.
   */
  private toggleServer(event: Event): Promise<boolean> {
    return this.access.setEnabled((event.target as HTMLInputElement).checked);
  }

  /** Reads the status again, after a registration changed it. */
  private reload(): void {
    this.access.reload();
  }
}
