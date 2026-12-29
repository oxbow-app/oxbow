import { AgentCallIndicatorComponent } from '@mcp/live-calls/agent-call-indicator/agent-call-indicator.component';
import { Component, computed, inject } from '@angular/core';
import { LucideClock, LucideLoaderCircle, LucideLock, LucideTriangleAlert } from '@lucide/angular';
import { ConnectionStateService } from '@session/connection-state.service';
import { SessionStateService } from '@session/session-state.service';
import { TransactionBarComponent } from '@transaction/transaction-bar/transaction-bar.component';

/**
 * The window status bar. The left side is a slot for the active tab (`[statusStart]`: row and column counts,
 * pagination, timing); the right side shows Read Only for a read-only connection and the session time zone, then
 * the `[statusEnd]` slot (the Export button). The connection's name and engine are left to the sidebar's header,
 * which always shows them. A lost or reconnecting connection, or a switch to another connection or database,
 * shows before the time zone; a rolled-back transaction shows a dismissable notice above the bar, and an open
 * transaction its Commit and Roll Back strip. An agent call that runs for a while shows first, with Cancel for a
 * statement.
 */
@Component({
  selector: 'app-status-bar',
  imports: [
    AgentCallIndicatorComponent,
    LucideClock,
    LucideLoaderCircle,
    LucideLock,
    LucideTriangleAlert,
    TransactionBarComponent,
  ],
  templateUrl: './status-bar.component.html',
  styleUrl: './status-bar.component.css',
})
export class StatusBarComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly connectionState = inject(ConnectionStateService);

  private readonly connection = this.sessionState.connection;
  private readonly switchingTo = this.sessionState.switchingTo;
  private readonly readOnly = this.sessionState.readOnly;
  private readonly timeZone = this.sessionState.timeZone;
  private readonly timeZoneLabel = computed(() => `Session time zone: ${this.timeZone()}`);
}
