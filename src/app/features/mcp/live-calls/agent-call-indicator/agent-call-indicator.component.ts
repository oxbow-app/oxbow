import { Component, computed, inject } from '@angular/core';
import { LucideBot } from '@lucide/angular';
import { AgentCallsService } from '@mcp/live-calls/agent-calls.service';
import { describeCall } from '@mcp/live-calls/describe-call';

/**
 * The agent call running now, in the status bar: who is doing what on which connection, with Cancel for a
 * statement. With several at once it shows the latest and how many more.
 */
@Component({
  selector: 'app-agent-call-indicator',
  imports: [LucideBot],
  templateUrl: './agent-call-indicator.component.html',
  styleUrl: './agent-call-indicator.component.css',
})
export class AgentCallIndicatorComponent {
  private readonly agentCalls = inject(AgentCallsService);

  private readonly latest = computed(() => {
    const calls = this.agentCalls.calls();
    const call = calls.at(-1);
    return call ? { key: call.key, more: calls.length - 1, ...describeCall(call) } : null;
  });

  private cancel(key: string): Promise<void> {
    return this.agentCalls.cancel(key);
  }
}
