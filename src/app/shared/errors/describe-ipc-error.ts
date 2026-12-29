import { IpcError } from '@core/ipc/errors/ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { describeDriverError } from '@shared/errors/families/describe-driver-error';
import { describeConnectionStoreError } from '@shared/errors/families/describe-connection-store-error';
import { describeSecretError } from '@shared/errors/families/describe-secret-error';
import { describeHistoryError } from '@shared/errors/families/describe-history-error';
import { describeCommandFailure } from '@shared/errors/families/describe-command-failure';
import { describeExportError } from '@shared/errors/families/describe-export-error';
import { describeImportError } from '@shared/errors/families/describe-import-error';
import { describeSavedQueryError } from '@shared/errors/families/describe-saved-query-error';
import { describeSqlFileError } from '@shared/errors/families/describe-sql-file-error';
import { describeTunnelError } from '@shared/errors/families/describe-tunnel-error';
import { describeUpdateError } from '@shared/errors/families/describe-update-error';
import { describeBackupError } from '@shared/errors/families/describe-backup-error';
import { describeTransportError } from '@shared/errors/families/describe-transport-error';

/**
 * Apple-style copy for every `IpcError` kind, so no screen shows a raw Rust error. Each family of errors has its
 * own describer in `families/`; this only sends each kind to its family. Both levels are exhaustive: a new kind on
 * the Rust side fails the build here until it is routed, and in its family until it has copy.
 */
export function describeIpcError(error: IpcError): ErrorDescription {
  switch (error.kind) {
    case 'unsupportedEngine':
    case 'unreachable':
    case 'authenticationFailed':
    case 'accessDenied':
    case 'unsupportedAuthentication':
    case 'databaseNotFound':
    case 'tls':
    case 'clientCertificate':
    case 'query':
    case 'cancelled':
    case 'timedOut':
    case 'connectionLost':
    case 'sinkClosed':
      return describeDriverError(error);
    case 'corrupt':
    case 'unsupportedVersion':
    case 'io':
      return describeConnectionStoreError(error);
    case 'unavailable':
    case 'backend':
      return describeSecretError(error);
    case 'historyIo':
      return describeHistoryError(error);
    case 'sessionNotFound':
    case 'connectionNotFound':
    case 'resultNotFound':
    case 'invalidChange':
    case 'changeFailed':
    case 'rowCountMismatch':
    case 'transactionFailed':
    case 'mcpSettings':
    case 'claudeCodeNotFound':
    case 'claudeCodeFailed':
    case 'defaultAccountFolder':
    case 'mcpAppFailed':
    case 'connectionReset':
    case 'unknownSourceColumn':
    case 'unknownTargetColumn':
    case 'nothingToImport':
    case 'invalidNewTable':
    case 'createTableFailed':
    case 'importRowFailed':
    case 'importStopped':
    case 'explainRefused':
    case 'readOnlyConnection':
    case 'missingParameter':
    case 'adminRefused':
    case 'transactionRefused':
    case 'definitionRefused':
    case 'definitionFailed':
    case 'invalidSchemaChange':
    case 'schemaChangeFailed':
      return describeCommandFailure(error);
    case 'writeFailed':
    case 'tooManyRows':
    case 'notText':
    case 'needsLoadedRows':
    case 'rowOutOfRange':
    case 'columnOutOfRange':
    case 'emptyTableName':
      return describeExportError(error);
    case 'fileUnreadable':
    case 'unknownImportFormat':
    case 'notUtf8':
    case 'malformedRow':
    case 'wrongValueCount':
    case 'spreadsheetUnreadable':
    case 'sheetNotFound':
    case 'cellError':
    case 'invalidJson':
    case 'notAnObject':
    case 'noFileColumns':
      return describeImportError(error);
    case 'savedQueriesCorrupt':
    case 'savedQueriesUnsupportedVersion':
    case 'savedQueriesIo':
    case 'savedQueryNotFound':
    case 'emptyQueryName':
    case 'queryFolderNotFound':
    case 'emptyFolderName':
      return describeSavedQueryError(error);
    case 'sqlFileMissing':
    case 'sqlFileNotText':
    case 'sqlFileChanged':
    case 'sqlFileIo':
      return describeSqlFileError(error);
    case 'sshUnreachable':
    case 'sshAuthFailed':
    case 'sshKey':
    case 'sshAgent':
    case 'sshUnknownHostKey':
    case 'sshHostKeyMismatch':
    case 'sshForwardRefused':
    case 'sshKnownHosts':
      return describeTunnelError(error);
    case 'updateCheckFailed':
    case 'updateDownloadFailed':
    case 'updateNotSigned':
    case 'updateInstallFailed':
    case 'noUpdatePending':
    case 'updatePreferencesIo':
      return describeUpdateError(error);
    case 'backupWriteFailed':
    case 'backupStopped':
    case 'backupUnreadableRows':
    case 'backupListFailed':
    case 'restoreFileUnreadable':
    case 'restoreFileNotText':
    case 'restoreIntoReadOnly':
    case 'restoreIntoNotEmpty':
    case 'restoreNotConfirmed':
    case 'restoreFailed':
    case 'restoreStopped':
      return describeBackupError(error);
    case 'transport':
      return describeTransportError(error);
  }
}
