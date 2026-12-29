import { ErrorDescription } from '@shared/errors/error-description';
import { UpdateError } from '@core/ipc/errors/update-error';

/** The message for an `UpdateError`, one case per kind. */
export function describeUpdateError(error: UpdateError): ErrorDescription {
  switch (error.kind) {
    case 'updateCheckFailed':
      return {
        title: 'Oxbow couldn’t check for updates. Check your internet connection and try again.',
        detail: null,
      };
    case 'updateDownloadFailed':
      return {
        title:
          'The update didn’t finish downloading. Check your internet connection and try again.',
        detail: null,
      };
    case 'updateNotSigned':
      return {
        title: 'The downloaded update isn’t signed by Oxbow, so it wasn’t installed.',
        detail: 'Download the new version from the Oxbow website instead.',
      };
    case 'updateInstallFailed':
      return {
        title: 'Oxbow couldn’t install the update. The current version is unchanged.',
        detail:
          'Check that Oxbow is in a folder you can write to, such as Applications, and try again.',
      };
    case 'noUpdatePending':
      return { title: 'There’s no update to install. Check for updates again.', detail: null };
    case 'updatePreferencesIo':
      return {
        title: 'Oxbow couldn’t save the update setting. Check the disk and its permissions.',
        detail: null,
      };
  }
}
