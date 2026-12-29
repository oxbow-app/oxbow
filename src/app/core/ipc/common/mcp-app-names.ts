import { McpApp } from '@core/ipc/common/mcp-app';

/** Each app's product name, as menus, notes and errors show it. */
export const MCP_APP_NAMES: Readonly<Record<McpApp, string>> = {
  claudeDesktop: 'Claude Desktop',
  cursor: 'Cursor',
  codex: 'Codex',
  windsurf: 'Windsurf',
  antigravity: 'Antigravity',
  geminiCli: 'Gemini CLI',
};
