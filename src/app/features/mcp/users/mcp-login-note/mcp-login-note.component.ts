import { Component, computed, inject, input, resource } from '@angular/core';
import { LucideCircleCheck, LucideInfo, LucideTriangleAlert } from '@lucide/angular';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { McpQueryAccess } from '@mcp/ipc/mcp-status';
import { toLoginNote } from '@mcp/users/mcp-login-note/to-login-note';

/**
 * What the login agents use on a connection can do, checked against the database itself: Oxbow's own checks are a
 * filter, and only the login's grants stop what the filter misses. Shown while the connection shares queries.
 */
@Component({
  selector: 'app-mcp-login-note',
  imports: [LucideCircleCheck, LucideInfo, LucideTriangleAlert],
  templateUrl: './mcp-login-note.component.html',
  styleUrl: './mcp-login-note.component.css',
})
export class McpLoginNoteComponent {
  private readonly ipc = inject(McpIpcService);

  readonly connectionId = input.required<string>();
  /** The separate MCP user, or null for the connection's own; a change means another login to check. */
  readonly mcpUser = input.required<string | null>();
  readonly queries = input.required<McpQueryAccess>();

  private readonly privileges = resource({
    params: () => ({ connectionId: this.connectionId(), mcpUser: this.mcpUser() }),
    loader: ({ params }) => this.ipc.checkLogin(params.connectionId),
  });

  private readonly note = computed(() => {
    const privileges = this.privileges.hasValue() ? this.privileges.value() : null;
    return privileges ? toLoginNote(privileges, this.queries()) : null;
  });
}
