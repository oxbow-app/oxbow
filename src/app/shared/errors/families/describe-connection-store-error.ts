import { ErrorDescription } from '@shared/errors/error-description';
import { ConnectionStoreError } from '@core/ipc/errors/ipc-error';

/** The message for a `ConnectionStoreError`, one case per kind. */
export function describeConnectionStoreError(error: ConnectionStoreError): ErrorDescription {
  switch (error.kind) {
    case 'corrupt':
      return {
        title: 'Oxbow can’t read its saved connections. The connections file is damaged.',
        detail: null,
      };
    case 'unsupportedVersion':
      return {
        title:
          'The saved connections were written by a newer version of Oxbow. Update Oxbow to open them.',
        detail: `File version ${error.version}`,
      };
    case 'io':
      return {
        title:
          'Oxbow couldn’t read or write its saved connections. Check the disk and its permissions.',
        detail: null,
      };
  }
}
