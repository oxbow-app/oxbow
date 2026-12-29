import { McpRegistration } from './mcp-registration';
import { AccountClient } from '@core/ipc/common/account-client';
import { McpApp } from '@core/ipc/common/mcp-app';
import { EngineKind } from '@core/ipc/common/engine-kind';

/** The MCP tab's state (Rust `commands::mcp::McpStatus`). */
export type McpStatus = {
  readonly enabled: boolean;
  /** Names of the clients connected right now (`claude-code`). */
  readonly clients: readonly string[];
  readonly connections: readonly McpConnectionRow[];
  /** Whether the `oxbow-mcp` bridge exists next to the app; a development build may not have built it. */
  readonly bridgeFound: boolean;
  /** What to run in a terminal to register the server in Claude Code. */
  readonly claudeCodeCommand: string;
  /** Whether Claude Code has Oxbow registered, and whether that still points at this app's bridge. */
  readonly claudeCode: McpRegistration;
  /** The other accounts of Claude Code, Codex and Gemini CLI Oxbow was added to, in the order they were added. */
  readonly accountFolders: readonly McpAccountFolder[];
  /** The same for every other app, in the order Settings lists them. */
  readonly apps: readonly McpAppRegistration[];
};

/**
 * Another account of `client`, kept in the folder its variable points to (Rust
 * `commands::mcp::AccountFolderStatus`).
 */
export type McpAccountFolder = {
  readonly client: AccountClient;
  readonly folder: string;
  /** What to run in a terminal to register the server in that account; only Claude Code's, whose CLI does it. */
  readonly command: string | null;
  readonly registration: McpRegistration;
};

/** Whether one app has Oxbow registered (Rust `commands::mcp::AppRegistration`). */
export type McpAppRegistration = {
  readonly app: McpApp;
  readonly registration: McpRegistration;
};

/**
 * Whether agents may propose row changes on a connection (Rust `mcp::ChangesAccess`). `reviewInOxbow`: they open
 * as pending grid edits on the table's tab, and only the user's Save runs them. Independent of the queries.
 */
export type McpChangesAccess = 'off' | 'reviewInOxbow';

/**
 * What one connection shares with agents (Rust `mcp::ConnectionAccess`). Queries, proposed changes or the editor
 * turn the schema on, and turning the schema off turns them off.
 */
export type McpConnectionAccess = {
  /** Schemas, tables, views and their structure. */
  readonly schema: boolean;
  readonly queries: McpQueryAccess;
  readonly changes: McpChangesAccess;
  /** Whether agents may leave SQL in a new editor tab (`open_query`); never on a protected connection. */
  readonly editor: boolean;
};

/** A saved connection in the Sharing table (Rust `commands::mcp::McpConnectionRow`). */
export type McpConnectionRow = {
  readonly id: string;
  readonly name: string;
  readonly engine: EngineKind;
  /** On this Mac without a tunnel; sharing the others puts real data in front of an agent. */
  readonly local: boolean;
  readonly access: McpConnectionAccess;
  /** The separate database user the MCP logs in as, or null for the connection's own user. */
  readonly mcpUser: string | null;
  /** The tables and columns hidden from agents on it. */
  readonly hidden: McpHiddenObjects;
  /** Protected: agents never change its rows directly, so Read & Write is not offered. */
  readonly protected: boolean;
};

/** One column hidden from agents; the rest of its table stays visible (Rust `mcp::HiddenColumn`). */
export type McpHiddenColumn = {
  readonly schema: string;
  readonly table: string;
  readonly column: string;
};

/**
 * What one connection hides from agents (Rust `mcp::HiddenObjects`). A convenience, not a guarantee: only a
 * separate MCP user without grants on them keeps SQL from reaching them.
 */
export type McpHiddenObjects = {
  readonly tables: readonly McpHiddenTable[];
  readonly columns: readonly McpHiddenColumn[];
};

/** A table or view hidden from agents with all its columns (Rust `mcp::HiddenTable`). */
export type McpHiddenTable = {
  /** The schema, or in MySQL the database. */
  readonly schema: string;
  readonly table: string;
};

/**
 * What agents may run on a connection's data (Rust `mcp::QueryAccess`). `readOnly`: single reads, rolled back.
 * `readWrite`: reads plus single row changes (INSERT, UPDATE, DELETE), each committed.
 */
export type McpQueryAccess = 'off' | 'readOnly' | 'readWrite';
