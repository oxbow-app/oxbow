/** A tool call that just started (Rust `mcp::CallStarted`). */
export type McpCallStarted = {
  readonly kind: 'started';
  /** The request key; `cancelCall` takes it. */
  readonly key: string;
  readonly client: string | null;
  readonly tool: string;
  /** The connection's saved name, or the argument as the agent gave it. */
  readonly connection: string | null;
};

/** A tool call that ended, however it ended (Rust `mcp::CallEvent::Ended`). */
export type McpCallEnded = {
  readonly kind: 'ended';
  readonly key: string;
};

/** A tool call started or ended (Rust `mcp::CallEvent`). */
export type McpCallEvent = McpCallStarted | McpCallEnded;
