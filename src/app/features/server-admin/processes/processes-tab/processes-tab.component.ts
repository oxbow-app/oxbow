import { Component, computed, effect, inject, input, resource, signal } from '@angular/core';
import { LucideCircleStop, LucideOctagonX, LucideRefreshCw } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';
import { injectAdminSession } from '@server-admin/inject-admin-session';
import { ElapsedPipe } from '@server-admin/processes/elapsed.pipe';
import { StopRequest } from '@server-admin/processes/models/stop-request';
import { SessionStateService } from '@session/session-state.service';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { TabsService } from '@tabs/tabs.service';

/** How often the list reads the server again while the tab is in front. */
const REFRESH_MS = 3000;

/**
 * The Processes tab: the sessions connected to the server (user, database, client, state, time, query), read
 * again every few seconds while the tab is in front, with Cancel Query and Kill Session after a confirmation.
 * It reads on a session of its own, so it keeps working while the editor runs a long statement. On a read-only
 * connection the list is there but nothing can be stopped.
 */
@Component({
  selector: 'app-processes-tab',
  imports: [
    ConfirmSheetComponent,
    ElapsedPipe,
    ErrorMessageComponent,
    IconButtonComponent,
    LucideCircleStop,
    LucideOctagonX,
    LucideRefreshCw,
    SwitchComponent,
  ],
  templateUrl: './processes-tab.component.html',
  styleUrl: './processes-tab.component.css',
})
export class ProcessesTabComponent {
  private readonly ipc = inject(ServerAdminIpcService);
  private readonly tabs = inject(TabsService);
  private readonly sessionState = inject(SessionStateService);

  /** This tab's id, to refresh only while it is the active one. */
  readonly tabId = input.required<string>();

  private readonly adminSession = injectAdminSession();
  private readonly processes = resource({
    params: () => this.adminSession.value(),
    loader: ({ params: sessionId }) => this.ipc.listProcesses(sessionId),
  });
  private readonly autoRefresh = signal(true);
  private readonly readOnly = this.sessionState.readOnly;

  private readonly list = computed(() =>
    this.processes.hasValue() ? this.processes.value().processes : [],
  );
  private readonly seesAll = computed(() =>
    this.processes.hasValue() ? this.processes.value().seesAll : true,
  );
  private readonly loadError = computed(() => {
    const failure = this.processes.error() ?? this.adminSession.error();
    return failure ? describeIpcError(toIpcError(failure)) : null;
  });

  private readonly stopping = signal<StopRequest | null>(null);
  private readonly busy = signal(false);
  private readonly stopError = signal<string | null>(null);
  private readonly prompt = computed(() => {
    const request = this.stopping();
    if (request === null) {
      return null;
    }
    const who = request.process.user ? ` of ${request.process.user}` : '';
    return request.action === 'cancelQuery'
      ? {
          heading: `Cancel the query of session ${request.process.id}?`,
          message: `The statement the session${who} runs stops with an error. The session stays connected.`,
          confirmLabel: 'Cancel Query',
        }
      : {
          heading: `Kill session ${request.process.id}?`,
          message: `The session${who} is disconnected and its open transaction is rolled back.`,
          confirmLabel: 'Kill Session',
        };
  });

  constructor() {
    // A timer is a side effect with no signal equivalent; it runs only while the tab is in front.
    effect((onCleanup) => {
      const visible = this.tabs.activeId() === this.tabId();
      if (!visible || !this.autoRefresh() || this.adminSession.value() === undefined) {
        return;
      }
      const timer = setInterval(() => this.processes.reload(), REFRESH_MS);
      onCleanup(() => clearInterval(timer));
    });
  }

  private ask(request: StopRequest): void {
    this.stopError.set(null);
    this.stopping.set(request);
  }

  private async confirmStop(): Promise<void> {
    const request = this.stopping();
    const sessionId = this.adminSession.value();
    if (request === null || sessionId === undefined) {
      return;
    }
    this.busy.set(true);
    try {
      await (request.action === 'cancelQuery'
        ? this.ipc.cancelQuery(sessionId, request.process.id)
        : this.ipc.killSession(sessionId, request.process.id));
      this.stopping.set(null);
      this.processes.reload();
    } catch (failure) {
      this.stopError.set(describeIpcError(toIpcError(failure)).title);
    } finally {
      this.busy.set(false);
    }
  }
}
