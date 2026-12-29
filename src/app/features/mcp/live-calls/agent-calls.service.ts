import { DestroyRef, Service, inject, signal } from '@angular/core';
import { McpCallStarted } from '@mcp/ipc/mcp-call-event';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/** Calls shorter than this never show: most take a few milliseconds, and the bar would flicker. */
export const SHOW_CALLS_AFTER_MS = 500;

/**
 * The agent tool calls running now, for the status bar. A call shows once it has run for `SHOW_CALLS_AFTER_MS`
 * and goes when it ends.
 */
@Service()
export class AgentCallsService {
  private readonly ipc = inject(McpIpcService);

  /** The calls that ran long enough to show, oldest first. */
  readonly calls = signal<readonly McpCallStarted[]>([]);
  private readonly pending = new Map<string, ReturnType<typeof setTimeout>>();

  constructor() {
    const listening = this.ipc.onCall((event) => {
      if (event.kind === 'started') {
        this.pending.set(
          event.key,
          setTimeout(() => {
            this.pending.delete(event.key);
            this.calls.update((calls) => [...calls, event]);
          }, SHOW_CALLS_AFTER_MS),
        );
        return;
      }
      clearTimeout(this.pending.get(event.key));
      this.pending.delete(event.key);
      this.calls.update((calls) => calls.filter((call) => call.key !== event.key));
    });
    unlistenOnDestroy(listening);
    inject(DestroyRef).onDestroy(() => this.pending.forEach((timer) => clearTimeout(timer)));
  }

  /** Stops the call's statement; its end event takes it off the list. */
  cancel(key: string): Promise<void> {
    return this.ipc.cancelCall(key);
  }
}
