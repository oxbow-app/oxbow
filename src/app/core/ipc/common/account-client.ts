/**
 * A client that can keep another account in a folder of its own, chosen with an environment variable (Rust
 * `mcp::AccountClient`): Claude Code (`CLAUDE_CONFIG_DIR`), Codex (`CODEX_HOME`) and Gemini CLI (`GEMINI_CLI_HOME`).
 */
export type AccountClient = 'claudeCode' | 'codex' | 'geminiCli';
