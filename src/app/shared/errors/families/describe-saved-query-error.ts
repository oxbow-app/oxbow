import { ErrorDescription } from '@shared/errors/error-description';
import { SavedQueryError } from '@core/ipc/errors/saved-query-error';

/** The message for a `SavedQueryError`, one case per kind. */
export function describeSavedQueryError(error: SavedQueryError): ErrorDescription {
  switch (error.kind) {
    case 'savedQueriesCorrupt':
      return {
        title:
          'The saved queries file is damaged, so Oxbow left it untouched. Check it in the app data folder.',
        detail: null,
      };
    case 'savedQueriesUnsupportedVersion':
      return {
        title:
          'The saved queries were written by a newer version of Oxbow. Update Oxbow to use them.',
        detail: null,
      };
    case 'savedQueriesIo':
      return {
        title:
          'Oxbow couldn’t read or write the saved queries. Check the disk and its permissions.',
        detail: null,
      };
    case 'savedQueryNotFound':
      return { title: 'This query no longer exists. It may have been deleted.', detail: null };
    case 'emptyQueryName':
      return { title: 'Give the query a name.', detail: null };
    case 'queryFolderNotFound':
      return { title: 'This folder no longer exists. It may have been deleted.', detail: null };
    case 'emptyFolderName':
      return { title: 'Give the folder a name.', detail: null };
  }
}
