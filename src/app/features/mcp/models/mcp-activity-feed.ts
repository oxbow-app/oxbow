import { Signal } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { McpActivityResult } from '@mcp/ipc/mcp-activity-entry';

/** The live list of tool calls `injectMcpActivityFeed` keeps. */
export type McpActivityFeed = {
  readonly items: Signal<readonly McpActivityItem[]>;
  /** Whether the log has been read once: until then the list is not known to be empty. */
  readonly loaded: Signal<boolean>;
  /** Empties the list after the log was cleared. */
  readonly clear: () => void;
};

/** One tool call as the Activity list shows it. */
export type McpActivityItem = {
  /** Unique within the list: the time plus the position. */
  readonly key: string;
  readonly client: string;
  /** The MCP tool the client called, for the tooltip. */
  readonly tool: string;
  /** What the call asked for in plain words ("Ran a query"). */
  readonly action: string;
  readonly connection: string | null;
  readonly sql: string | null;
  /** The engine to highlight `sql` with. */
  readonly engine: EngineKind;
  readonly result: McpActivityResult;
  /** What happened, ready to show: rows and time, or why it was blocked or failed. */
  readonly outcome: string;
  readonly time: string;
};
