const KNOWN: Readonly<Record<string, string>> = {
  'claude-code': 'Claude Code',
  'claude-ai': 'Claude Desktop',
};

/** The name to show for the MCP client that sent a proposal (`clientInfo.name`). */
export function agentName(client: string | null): string {
  if (client === null || client.trim() === '') {
    return 'An agent';
  }
  return KNOWN[client] ?? client;
}
