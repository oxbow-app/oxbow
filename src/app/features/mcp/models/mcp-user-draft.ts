/** The separate database user typed into the MCP user form. An empty password means the user has none. */
export type McpUserDraft = {
  user: string;
  password: string;
};
