/** An update could not be found, downloaded or installed (Rust `updates::UpdateError`). */
export type UpdateError =
  /** The releases server could not be reached, or its answer is not a valid release. */
  | { kind: 'updateCheckFailed' }
  /** The download broke off. */
  | { kind: 'updateDownloadFailed' }
  /** The package's signature does not match Oxbow's key; it was not installed. */
  | { kind: 'updateNotSigned' }
  /** The new version could not replace the installed app, which is left as it was. */
  | { kind: 'updateInstallFailed' }
  /** Download or install was asked for before a check found a version. */
  | { kind: 'noUpdatePending' }
  /** The update preferences file could not be written. */
  | { kind: 'updatePreferencesIo' };
