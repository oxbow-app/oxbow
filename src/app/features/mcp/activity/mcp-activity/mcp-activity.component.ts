import { Component, computed, inject, input, output, signal } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { McpConnectionRow } from '@mcp/ipc/mcp-status';
import { injectMcpActivityFeed } from '@mcp/activity/inject-mcp-activity-feed';
import { McpActivityListComponent } from '@mcp/activity/mcp-activity-list/mcp-activity-list.component';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { fileManagerName } from '@shared/platform/file-manager-name';
import { PLATFORM } from '@shared/platform/platform.token';

/** Filter value for "All connections". */
const ALL_CONNECTIONS = '';

/** Which calls the list shows: all, the ones that change data (or leave SQL to run), or the blocked ones. */
type OutcomeFilter = 'all' | 'changes' | 'blocked';

/** The tools whose calls change data or leave SQL that would: the Changes filter. */
const CHANGE_TOOLS: ReadonlySet<string> = new Set([
  'execute_statement',
  'propose_changes',
  'open_query',
]);

/** The Activity page of Settings › Agents: what agents asked for, live, filtered by outcome and by connection. */
@Component({
  selector: 'app-mcp-activity',
  imports: [
    ButtonComponent,
    ConfirmSheetComponent,
    PopupButtonComponent,
    McpActivityListComponent,
    SegmentedControlComponent,
  ],
  templateUrl: './mcp-activity.component.html',
  styleUrl: './mcp-activity.component.css',
})
export class McpActivityComponent {
  private readonly ipc = inject(McpIpcService);

  /** The connections the filter offers; their engines also highlight each entry's SQL. */
  readonly connections = input.required<readonly McpConnectionRow[]>();
  /** Whether the server is on, which decides what the empty list says. */
  readonly enabled = input.required<boolean>();
  /** Clearing the activity failed. */
  readonly failed = output<ErrorDescription>();

  /** The connection the activity is filtered to; `ALL_CONNECTIONS` for none. */
  private readonly activityFilter = signal(ALL_CONNECTIONS);
  private readonly engines = computed(
    () => new Map<string, EngineKind>(this.connections().map((row) => [row.id, row.engine])),
  );
  private readonly feed = injectMcpActivityFeed(
    () => (this.activityFilter() === ALL_CONNECTIONS ? null : this.activityFilter()),
    this.engines,
  );
  private readonly outcomeFilter = signal<OutcomeFilter>('all');
  /** Clearing removes calls from the log for good, so it asks first. */
  private readonly confirmingClear = signal(false);
  private readonly clearMessage = computed(() => {
    const name = this.connections().find((row) => row.id === this.activityFilter())?.name;
    return `${name ? `The calls on ${name}` : 'Every call'} will be removed from the log. This can’t be undone.`;
  });
  private readonly outcomes: readonly Segment<OutcomeFilter>[] = [
    { value: 'all', label: 'All' },
    { value: 'changes', label: 'Changes' },
    { value: 'blocked', label: 'Blocked' },
  ];
  private readonly allActivity = this.feed.items;
  /** Until the log is read once the list is not known to be empty, so the page shows neither. */
  private readonly loaded = this.feed.loaded;
  private readonly activity = computed(() => {
    const items = this.allActivity();
    switch (this.outcomeFilter()) {
      case 'changes':
        return items.filter((item) => CHANGE_TOOLS.has(item.tool));
      case 'blocked':
        return items.filter((item) => item.result === 'blocked');
      default:
        return items;
    }
  });
  private readonly showLogLabel = `Show Log in ${fileManagerName(inject(PLATFORM))}`;
  private readonly clearTitle = computed(() => {
    const filter = this.activityFilter();
    const name = this.connections().find((row) => row.id === filter)?.name;
    return name ? `Clears the activity of ${name}` : 'Clears the activity of every connection';
  });

  private setActivityFilter(event: Event): void {
    this.activityFilter.set((event.target as HTMLSelectElement).value);
  }

  /** Clears what the list shows: the chosen connection's calls, or all of them. */
  private async clearActivity(): Promise<void> {
    this.confirmingClear.set(false);
    const filter = this.activityFilter();
    try {
      await this.ipc.clearActivity(filter === ALL_CONNECTIONS ? undefined : filter);
      this.feed.clear();
    } catch (error) {
      this.failed.emit(describeIpcError(toIpcError(error)));
    }
  }

  private async revealLog(): Promise<void> {
    try {
      await this.ipc.revealActivityLog();
    } catch (error) {
      this.failed.emit(describeIpcError(toIpcError(error)));
    }
  }
}
