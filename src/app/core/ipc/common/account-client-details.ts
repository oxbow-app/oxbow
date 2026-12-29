import { AccountClient } from './account-client';

/** How Settings names each client, and the variable that points it at another account's folder. */
export const ACCOUNT_CLIENT_DETAILS: Readonly<
  Record<AccountClient, { readonly name: string; readonly variable: string }>
> = {
  claudeCode: { name: 'Claude Code', variable: 'CLAUDE_CONFIG_DIR' },
  codex: { name: 'Codex', variable: 'CODEX_HOME' },
  geminiCli: { name: 'Gemini CLI', variable: 'GEMINI_CLI_HOME' },
};
