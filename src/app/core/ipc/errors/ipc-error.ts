import { AccountClient } from '@core/ipc/common/account-client';
import { BackupError } from './backup-error';
import { DriverError } from './driver-error';
import { ExplainRefusal } from './explain-refusal';
import { AdminRefusal } from './admin-refusal';
import { TransactionRefusal } from './transaction-refusal';
import { DefinitionOutcome } from './definition-outcome';
import { DefinitionRefusal } from './definition-refusal';
import { ReadOnlyRefusal } from './read-only-refusal';
import { SavedQueryError } from './saved-query-error';
import { SqlFileError } from './sql-file-error';
import { SecretError } from './secret-error';
import { TransportError } from './transport-error';
import { TunnelError } from './tunnel-error';
import { UpdateError } from './update-error';
import { McpApp } from '@core/ipc/common/mcp-app';
import { ExportFormat } from '@core/ipc/common/export-format';

/**
 * Every error an IPC service rejects with (Rust `commands::CommandError`, plus `transport`). `kind` is
 * unique across all members, so a `switch (error.kind)` covers everything.
 */
export type IpcError =
  | DriverError
  | ConnectionStoreError
  | SecretError
  | HistoryError
  | CommandFailure
  | ExportError
  | ImportError
  | SavedQueryError
  | SqlFileError
  | TunnelError
  | UpdateError
  | BackupError
  | TransportError;

/**
 * Errors that only exist at the command level (Rust `commands::CommandFailure`). For `applyEdits`, `index`
 * is the position (from 0) of the change that failed; for an import, `row` is the file row (from 1, header
 * not counted). Nothing was committed in any of these cases, except for `schemaChangeFailed` (see there).
 */
export type CommandFailure =
  | { kind: 'sessionNotFound'; sessionId: string }
  | { kind: 'connectionNotFound'; connectionId: string }
  /** The buffered result was released or its session closed. */
  | { kind: 'resultNotFound'; resultId: string }
  | { kind: 'invalidChange'; index: number; error: EditError }
  | { kind: 'changeFailed'; index: number; error: DriverError }
  /** An update or delete matched 0 or several rows: the grid was stale or the key is not unique. */
  | { kind: 'rowCountMismatch'; index: number; rowsAffected: number | null }
  | { kind: 'transactionFailed'; error: DriverError }
  /** `mcp.json` or the MCP activity log could not be read or written. */
  | { kind: 'mcpSettings'; message: string }
  /** `claude` is not installed where Oxbow looks; `command` is the line to run by hand. */
  | { kind: 'claudeCodeNotFound'; command: string }
  /** `claude mcp add` failed; `message` is its output. */
  | { kind: 'claudeCodeFailed'; message: string }
  /**
   * The folder chosen as another account of `client` is its default account's own (`~/.claude`, Codex's home, or
   * the home folder for Gemini CLI), which the client's main row covers.
   */
  | { kind: 'defaultAccountFolder'; client: AccountClient }
  /** `app`'s config could not be updated (not valid JSON or TOML, not writable); `message` says why. */
  | { kind: 'mcpAppFailed'; app: McpApp; message: string }
  /**
   * The connection was lost under the statement, which is not re-run. `statementMayHaveRun`: it may have taken
   * effect. `transactionLost`: an open transaction was rolled back. `reconnected`: the session has a new
   * connection. `message` is ready to show.
   */
  | {
      kind: 'connectionReset';
      statementMayHaveRun: boolean;
      transactionLost: boolean;
      reconnected: boolean;
      message: string;
    }
  /** An import names a file column the file does not have (it changed since the preview). */
  | { kind: 'unknownSourceColumn'; name: string }
  /** An import names a column the table does not have. */
  | { kind: 'unknownTargetColumn'; name: string }
  | { kind: 'nothingToImport' }
  | { kind: 'invalidNewTable'; error: DdlError }
  | { kind: 'createTableFailed'; error: DriverError }
  | { kind: 'importRowFailed'; row: number; error: DriverError }
  | { kind: 'importStopped' }
  /** No plan was asked for: the statement cannot have one, or may not run to time one. Nothing was sent. */
  | { kind: 'explainRefused'; reason: ExplainRefusal }
  /** The connection is read only and the statement would change something; nothing was sent. */
  | { kind: 'readOnlyConnection'; reason: ReadOnlyRefusal }
  /** The statement uses the query parameter `name`, which was given no value; nothing was sent. */
  | { kind: 'missingParameter'; name: string }
  /** A server administration request Oxbow refused; nothing was sent. */
  | { kind: 'adminRefused'; reason: AdminRefusal }
  /** The session's open transaction stopped the statement or the task; nothing was sent. */
  | { kind: 'transactionRefused'; reason: TransactionRefusal }
  /** A new definition of a function, procedure or trigger Oxbow refused; nothing was sent. */
  | { kind: 'definitionRefused'; reason: DefinitionRefusal }
  /**
   * The server rejected a new definition: `line` is the script line it pointed at (from 1), when it did, and
   * `outcome` whether the object kept its old definition.
   */
  | {
      kind: 'definitionFailed';
      line: number | null;
      outcome: DefinitionOutcome;
      error: DriverError;
    }
  /** Schema change `index` (from 0) can't be turned into DDL; nothing was sent. */
  | { kind: 'invalidSchemaChange'; index: number; error: DdlError }
  /**
   * The server rejected schema changes `index` to `last` (from 0), sent as one statement: the same change unless
   * MySQL got several in one `ALTER TABLE`. The first `applied` changes stay applied: none when the engine rolled
   * the batch back (PostgreSQL), every change before `index` when it can't (MySQL).
   */
  | {
      kind: 'schemaChangeFailed';
      index: number;
      last: number;
      applied: number;
      error: DriverError;
    };

/** The saved connections file could not be read or written (Rust `connections::ConnectionStoreError`). */
export type ConnectionStoreError =
  { kind: 'corrupt' } | { kind: 'unsupportedVersion'; version: number } | { kind: 'io' };

/** Why a table or column definition could not be turned into DDL (Rust `ddl::DdlError`). */
export type DdlError =
  | { kind: 'emptyName' }
  | { kind: 'noColumns'; table: string }
  | { kind: 'columnsMismatch'; name: string }
  /** `reason` is a short English phrase, such as "it ends the statement". */
  | { kind: 'invalidType'; column: string; reason: string }
  | { kind: 'invalidDefault'; column: string; reason: string }
  | { kind: 'renameInAlter'; column: string };

/** Why a pending grid edit could not be turned into SQL (Rust `edits::EditError`). */
export type EditError =
  { kind: 'missingKey' } | { kind: 'nullKey'; column: string } | { kind: 'emptySet' };

/** Why an export could not be written (Rust `export::ExportError`). */
export type ExportError =
  /** The file could not be written: disk full, no permission, the folder is gone. `message` is the OS text. */
  | { kind: 'writeFailed'; message: string }
  /** The format holds fewer rows than the result (Excel: 1,048,576 per sheet, header included). */
  | { kind: 'tooManyRows'; format: ExportFormat; limit: number }
  /** A binary format (Excel) was asked for as text, for the clipboard. */
  | { kind: 'notText'; format: ExportFormat }
  /** Copy only takes loaded rows; running the query again is for files. */
  | { kind: 'needsLoadedRows' }
  | { kind: 'rowOutOfRange'; index: number }
  | { kind: 'columnOutOfRange'; index: number }
  /** SQL INSERT export without a target table name. */
  | { kind: 'emptyTableName' };

/** The query history file could not be read or written (Rust `services::HistoryError`). */
export type HistoryError = { kind: 'historyIo' };

/**
 * A file could not be read for an import (Rust `import::ImportError`). Rows count from 1, without the
 * header row, as the preview numbers them.
 */
export type ImportError =
  /** The file could not be opened or read (moved, deleted, no permission). */
  | { kind: 'fileUnreadable'; message: string }
  /** The extension is none of the formats Oxbow imports, and no format was given. */
  | { kind: 'unknownImportFormat' }
  | { kind: 'notUtf8'; row: number }
  /** A CSV or TSV row could not be parsed (an unclosed quote, for example). */
  | { kind: 'malformedRow'; row: number; message: string }
  | { kind: 'wrongValueCount'; row: number; expected: number; found: number }
  /** Damaged, password-protected, or not really a spreadsheet. */
  | { kind: 'spreadsheetUnreadable'; message: string }
  | { kind: 'sheetNotFound'; sheet: string }
  /** A spreadsheet cell holds an error value such as `#DIV/0!`. */
  | { kind: 'cellError'; row: number; column: string; error: string }
  | { kind: 'invalidJson'; message: string }
  | { kind: 'notAnObject'; row: number }
  /** The file, or its sheet, is empty. */
  | { kind: 'noFileColumns' };
