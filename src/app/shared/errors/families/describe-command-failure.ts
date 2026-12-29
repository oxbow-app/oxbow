import { ErrorDescription } from '@shared/errors/error-description';
import { describeDriverError } from '@shared/errors/families/describe-driver-error';
import { CommandFailure, DdlError } from '@core/ipc/errors/ipc-error';
import { ReadOnlyRefusal } from '@core/ipc/errors/read-only-refusal';
import { ACCOUNT_CLIENT_DETAILS } from '@core/ipc/common/account-client-details';
import { MCP_APP_NAMES } from '@core/ipc/common/mcp-app-names';
import { EXPLAIN_REFUSALS } from '@shared/errors/explain-refusals';
import { ADMIN_REFUSALS } from '@shared/errors/admin-refusals';
import { TRANSACTION_REFUSALS } from '@shared/errors/transaction-refusals';
import { DEFINITION_OUTCOMES } from '@shared/errors/definition-outcomes';
import { DEFINITION_REFUSALS } from '@shared/errors/definition-refusals';
import { rowNumber } from '@shared/errors/row-number';

/** The message for a `CommandFailure`, one case per kind. */
export function describeCommandFailure(error: CommandFailure): ErrorDescription {
  switch (error.kind) {
    case 'sessionNotFound':
      return { title: 'This connection was closed. Connect again to continue.', detail: null };
    case 'connectionNotFound':
      return {
        title: 'This connection no longer exists. It may have been deleted.',
        detail: null,
      };
    case 'resultNotFound':
      return {
        title: 'This result is no longer available. Run the statement again.',
        detail: null,
      };
    case 'invalidChange':
      return {
        title: `Change ${error.index + 1} can’t be saved. Nothing was committed.`,
        detail: null,
      };
    case 'changeFailed':
      return {
        title: `The server rejected change ${error.index + 1}. Nothing was committed.`,
        detail: describeDriverError(error.error).detail,
      };
    case 'rowCountMismatch':
      return {
        title: `Change ${error.index + 1} didn’t match exactly one row. Refresh the table and try again.`,
        detail: null,
      };
    case 'transactionFailed':
      return {
        title: 'The changes couldn’t be committed. Nothing was saved.',
        detail: describeDriverError(error.error).detail,
      };
    case 'mcpSettings':
      return { title: 'The MCP settings couldn’t be saved.', detail: error.message };
    case 'claudeCodeNotFound':
      return {
        title: 'Claude Code isn’t installed where Oxbow looks. Run this in a terminal:',
        detail: error.command,
      };
    case 'claudeCodeFailed':
      return { title: 'Claude Code couldn’t update its settings.', detail: error.message };
    case 'defaultAccountFolder': {
      const { name, variable } = ACCOUNT_CLIENT_DETAILS[error.client];
      return {
        title: `That folder is ${name}’s own.`,
        detail: `The ${name} row covers it. Choose the folder your other account’s ${variable} points to.`,
      };
    }
    case 'mcpAppFailed':
      return {
        title: `${MCP_APP_NAMES[error.app]}’s settings couldn’t be updated.`,
        detail: error.message,
      };
    case 'connectionReset':
      return { title: error.message, detail: null };
    case 'unknownSourceColumn':
      return {
        title: `The file has no column “${error.name}”. It may have changed; choose it again.`,
        detail: null,
      };
    case 'unknownTargetColumn':
      return {
        title: `The table has no column “${error.name}”. Refresh the table and try again.`,
        detail: null,
      };
    case 'nothingToImport':
      return { title: 'Choose at least one column to import.', detail: null };
    case 'invalidNewTable':
      return {
        title: 'The new table can’t be created. Check its name and the column types.',
        detail: describeDdlError(error.error),
      };
    case 'createTableFailed':
      return {
        title: 'The server couldn’t create the table. Nothing was imported.',
        detail: describeDriverError(error.error).detail,
      };
    case 'importRowFailed':
      return {
        title: `The server rejected row ${rowNumber(error.row)}, so nothing was imported. Fix the row or the column’s type, and try again.`,
        detail: describeDriverError(error.error).detail,
      };
    case 'importStopped':
      return { title: 'The import was stopped. Nothing was imported.', detail: null };
    case 'explainRefused':
      return { title: EXPLAIN_REFUSALS[error.reason], detail: null };
    case 'readOnlyConnection':
      return {
        title: READ_ONLY_TITLES[error.reason],
        detail: 'Turn off Read Only in the connection’s settings to run it.',
      };
    case 'missingParameter':
      return {
        title: `The statement uses :${error.name}, which has no value. Run it again to fill it in.`,
        detail: null,
      };
    case 'adminRefused':
      return { title: ADMIN_REFUSALS[error.reason], detail: null };
    case 'transactionRefused':
      return { title: TRANSACTION_REFUSALS[error.reason], detail: null };
    case 'definitionRefused':
      return { title: DEFINITION_REFUSALS[error.reason], detail: null };
    case 'definitionFailed':
      return {
        title: `${rejectedAt(error.line)} ${DEFINITION_OUTCOMES[error.outcome]}`,
        detail: describeDriverError(error.error).detail,
      };
    case 'invalidSchemaChange':
      return {
        title: `Change ${error.index + 1} can’t be applied. Nothing was changed.`,
        detail: describeDdlError(error.error),
      };
    case 'schemaChangeFailed':
      return {
        title: `The server rejected ${changeRange(error.index, error.last)}. ${appliedBefore(error.applied)}`,
        detail: describeDriverError(error.error).detail,
      };
  }
}

/** Where the server rejected a definition, when it said. */
function rejectedAt(line: number | null): string {
  return line === null
    ? 'The server rejected the definition.'
    : `The server rejected the definition at line ${line}.`;
}

/** Why a read-only connection refused a statement. Nothing was sent, so each title says what the statement does. */
const READ_ONLY_TITLES: Record<ReadOnlyRefusal, string> = {
  changesData: 'This connection is read only, so statements that change data don’t run.',
  changesSchema: 'This connection is read only, so statements that change the schema don’t run.',
  turnsOffReadOnly:
    'This connection is read only, so statements that would turn that off don’t run.',
  executableComment:
    'This connection is read only, so statements with executable comments (/*! */) don’t run.',
  changesServer:
    'This connection is read only, so databases, users and other sessions can’t be changed.',
};

/** What is wrong with a table definition, in one line. */
function describeDdlError(error: DdlError): string {
  switch (error.kind) {
    case 'emptyName':
      return 'A name is empty.';
    case 'noColumns':
      return `Table “${error.table}” needs at least one column.`;
    case 'columnsMismatch':
      return `The columns of “${error.name}” don’t pair up.`;
    case 'invalidType':
      return `The type of column “${error.column}” isn’t valid: ${error.reason}.`;
    case 'invalidDefault':
      return `The default of column “${error.column}” isn’t valid: ${error.reason}.`;
    case 'renameInAlter':
      return `Column “${error.column}” can’t be renamed while its type changes.`;
  }
}

/** `change 3`, or `changes 3–5, sent together` when MySQL got them in one statement. */
function changeRange(index: number, last: number): string {
  return last === index ? `change ${index + 1}` : `changes ${index + 1}–${last + 1}, sent together`;
}

/** What stays applied when a schema change fails partway through a batch. */
function appliedBefore(applied: number): string {
  if (applied === 0) {
    return 'Nothing was changed.';
  }
  if (applied === 1) {
    return 'The change before it was applied; the rest weren’t.';
  }
  return `The ${applied} changes before it were applied; the rest weren’t.`;
}
