/** One tool call an agent made (Rust `mcp::ActivityEntry`). Never holds row data. */
export type McpActivityEntry = {
  /** RFC 3339, UTC. */
  readonly at: string;
  readonly client: string | null;
  readonly tool: string;
  readonly connectionId: string | null;
  readonly connectionName: string | null;
  readonly sql: string | null;
  readonly result: McpActivityResult;
  readonly rows: number | null;
  readonly millis: number;
  readonly message: string | null;
};

/**
 * How a tool call ended: `blocked` was refused by Oxbow before the database, `error` failed in it, `review` sent
 * proposed changes to Oxbow for the user to review (nothing ran).
 */
export type McpActivityResult = 'done' | 'blocked' | 'error' | 'review';
