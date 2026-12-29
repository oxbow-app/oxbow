import { ErrorDescription } from '@shared/errors/error-description';
import { SecretError } from '@core/ipc/errors/secret-error';
import { detectPlatform } from '@shared/platform/detect-platform';
import { secretStoreCopy } from '@shared/errors/secret-store-copy';

/** The message for a `SecretError`, one case per kind. */
export function describeSecretError(error: SecretError): ErrorDescription {
  switch (error.kind) {
    case 'unavailable':
      return { title: secretStoreCopy(detectPlatform()).unavailable, detail: null };
    case 'backend':
      return {
        title: secretStoreCopy(detectPlatform()).backend,
        detail: `While trying to ${error.operation} the password`,
      };
  }
}
