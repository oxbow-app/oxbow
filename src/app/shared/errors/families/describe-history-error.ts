import { ErrorDescription } from '@shared/errors/error-description';
import { HistoryError } from '@core/ipc/errors/ipc-error';

/** The message for a `HistoryError`, one case per kind. */
export function describeHistoryError(error: HistoryError): ErrorDescription {
  switch (error.kind) {
    case 'historyIo':
      return {
        title:
          'Oxbow couldn’t read or write the query history. Check the disk and its permissions.',
        detail: null,
      };
  }
}
