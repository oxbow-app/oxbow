import { Service } from '@angular/core';
import { listen } from '@tauri-apps/api/event';
import { invokeCommand } from '@core/ipc/invoke-command';
import { isChangeProposal } from '@mcp/ipc/is-change-proposal';
import { isMcpActivityEntry } from '@mcp/ipc/is-mcp-activity-entry';
import { isMcpCallEvent } from '@mcp/ipc/is-mcp-call-event';
import { isQueryDraft } from '@mcp/ipc/is-query-draft';
import { QueryDraft } from '@mcp/ipc/query-draft';
import { McpCallEvent } from '@mcp/ipc/mcp-call-event';
import { ChangeProposal } from '@table-tabs/ipc/change-proposal';
import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { McpApp } from '@core/ipc/common/mcp-app';
import { McpConnectionAccess, McpHiddenObjects } from './mcp-status';
import { McpStatus } from '@mcp/ipc/mcp-status';
import { McpLoginPrivileges } from '@mcp/ipc/mcp-login-privileges';

/**
 * Events Rust emits (`commands::mcp::MCP_ACTIVITY_EVENT`, `MCP_CLIENTS_EVENT`, `MCP_CHANGE_PROPOSAL_EVENT`,
 * `MCP_QUERY_DRAFT_EVENT`, `MCP_CALL_EVENT`).
 */
const MCP_ACTIVITY_EVENT = 'mcp-activity';
const MCP_CLIENTS_EVENT = 'mcp-clients';
const MCP_CHANGE_PROPOSAL_EVENT = 'mcp-change-proposal';
const MCP_QUERY_DRAFT_EVENT = 'mcp-query-draft';
const MCP_CALL_EVENT = 'mcp-call';

/** The MCP server: its switch, what each connection shares, its activity and the Claude Code registration. */
@Service()
export class McpIpcService {
  status(): Promise<McpStatus> {
    return invokeCommand('mcp_status');
  }

  /** Resolves with the status afterwards; connected clients are told the tools changed. */
  setEnabled(enabled: boolean): Promise<McpStatus> {
    return invokeCommand('set_mcp_enabled', { enabled });
  }

  setConnectionAccess(connectionId: string, access: McpConnectionAccess): Promise<McpStatus> {
    return invokeCommand('set_mcp_connection_access', { connectionId, access });
  }

  /**
   * Makes the MCP log in as `user` on this connection instead of the connection's own user. The password goes to
   * the keychain (an empty one means none); an open MCP session on the connection is closed.
   */
  setConnectionUser(connectionId: string, user: string, password: string): Promise<McpStatus> {
    return invokeCommand('set_mcp_connection_user', { connectionId, user, password });
  }

  /** Goes back to the connection's own user and deletes the separate user's password from the keychain. */
  clearConnectionUser(connectionId: string): Promise<McpStatus> {
    return invokeCommand('clear_mcp_connection_user', { connectionId });
  }

  /**
   * What the login agents use on this connection may do, read on the MCP's own session (so it connects if needed).
   * `null` for an engine without logins (SQLite).
   */
  checkLogin(connectionId: string): Promise<McpLoginPrivileges | null> {
    return invokeCommand('check_mcp_login', { connectionId });
  }

  /**
   * The statements that would create a read-only login named `user`, with the password hidden. Connects with the
   * connection's own login to read its schemas.
   */
  previewReadOnlyUser(connectionId: string, user: string): Promise<string[]> {
    return invokeCommand('preview_mcp_read_only_user', { connectionId, user });
  }

  /**
   * Creates a login named `user` that can only read, with the connection's own login and a generated password, and
   * makes it the connection's MCP user. Rejects with the database's error when that login may not create users.
   */
  createReadOnlyUser(connectionId: string, user: string): Promise<McpStatus> {
    return invokeCommand('create_mcp_read_only_user', { connectionId, user });
  }

  /** Protects the connection from agents' writes or not; protecting it turns Read & Write into Read Only. */
  setProtected(connectionId: string, isProtected: boolean): Promise<McpStatus> {
    return invokeCommand('set_mcp_connection_protected', { connectionId, protected: isProtected });
  }

  /** Replaces the tables and columns hidden from agents on this connection; empty lists hide nothing. */
  setHidden(connectionId: string, hidden: McpHiddenObjects): Promise<McpStatus> {
    return invokeCommand('set_mcp_hidden', { connectionId, hidden });
  }

  /** The latest tool calls, newest first (at most 200); only those of `connectionId` when given. */
  activity(connectionId?: string): Promise<McpActivityEntry[]> {
    return invokeCommand('list_mcp_activity', { connectionId: connectionId ?? null });
  }

  /** Clears the calls on `connectionId`, or every call when it is not given. */
  clearActivity(connectionId?: string): Promise<void> {
    return invokeCommand('clear_mcp_activity', { connectionId: connectionId ?? null });
  }

  /** Shows the activity log file in the system's file manager. */
  revealActivityLog(): Promise<void> {
    return invokeCommand('reveal_mcp_activity_log');
  }

  /**
   * Runs `claude mcp add` for the user: in the default account, or in the one kept in `folder`, which Settings
   * then lists. Rejects with `claudeCodeNotFound` (and the command) when it is not installed, and with
   * `defaultAccountFolder` when `folder` is the default account's own.
   */
  addToClaudeCode(folder?: string): Promise<void> {
    return invokeCommand('add_mcp_to_claude_code', { folder: folder ?? null });
  }

  /**
   * Adds Oxbow to `app`'s config file (a backup is kept next to it); some apps read it only at start. With
   * `folder`, to the account kept there (Codex and Gemini CLI), which Settings then lists. Rejects with
   * `mcpAppFailed` when the file is not valid JSON or TOML, or cannot be written, and with `defaultAccountFolder`
   * when `folder` is the default account's own.
   */
  addToApp(app: McpApp, folder?: string): Promise<void> {
    return invokeCommand('add_mcp_to_app', { app, folder: folder ?? null });
  }

  /**
   * Takes Oxbow out of Claude Code (`claude mcp remove`). Rejects with `claudeCodeNotFound` (its `command` is the
   * line to run by hand) or `claudeCodeFailed`. With `folder`, takes it out of that account and stops listing
   * it; an account that no longer has Oxbow is only forgotten.
   */
  removeFromClaudeCode(folder?: string): Promise<void> {
    return invokeCommand('remove_mcp_from_claude_code', { folder: folder ?? null });
  }

  /**
   * Takes Oxbow out of `app`'s config file, leaving the rest (a backup is kept). With `folder`, out of that
   * account, which Settings then stops listing. Rejects with `mcpAppFailed`.
   */
  removeFromApp(app: McpApp, folder?: string): Promise<void> {
    return invokeCommand('remove_mcp_from_app', { app, folder: folder ?? null });
  }

  /** Calls `handler` for every tool call as it ends, until the returned function is called. */
  onActivity(handler: (entry: McpActivityEntry) => void): Promise<() => void> {
    return listen<unknown>(MCP_ACTIVITY_EVENT, (event) => {
      if (isMcpActivityEntry(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /** Calls `handler` with each change proposal an agent sends (`propose_changes`), until the returned function is called. */
  onChangeProposal(handler: (proposal: ChangeProposal) => void): Promise<() => void> {
    return listen<unknown>(MCP_CHANGE_PROPOSAL_EVENT, (event) => {
      if (isChangeProposal(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /** Calls `handler` with the SQL each `open_query` leaves for the user, until the returned function is called. */
  onQueryDraft(handler: (draft: QueryDraft) => void): Promise<() => void> {
    return listen<unknown>(MCP_QUERY_DRAFT_EVENT, (event) => {
      if (isQueryDraft(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /** Calls `handler` when each tool call starts and ends, until the returned function is called. */
  onCall(handler: (event: McpCallEvent) => void): Promise<() => void> {
    return listen<unknown>(MCP_CALL_EVENT, (event) => {
      if (isMcpCallEvent(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /**
   * Stops the statement behind call `key` on the server, if it still runs; the agent gets the call's error. A call
   * that runs no statement goes on.
   */
  cancelCall(key: string): Promise<void> {
    return invokeCommand('cancel_mcp_call', { key });
  }

  /** Calls `handler` with the connected clients' names whenever they change. */
  onClients(handler: (clients: readonly string[]) => void): Promise<() => void> {
    return listen<unknown>(MCP_CLIENTS_EVENT, (event) => {
      const payload = event.payload;
      if (Array.isArray(payload) && payload.every((name) => typeof name === 'string')) {
        handler(payload);
      }
    });
  }
}
