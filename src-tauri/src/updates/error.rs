use serde::Serialize;

/// What can go wrong with an update. The updater's own error text (URLs, paths, HTTP details) is logged, never
/// sent: the frontend only needs to know which step failed.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateError {
    /// The releases server could not be reached, or what it answered is not a valid release.
    #[error("could not check for updates")]
    UpdateCheckFailed,
    /// The download broke off.
    #[error("could not download the update")]
    UpdateDownloadFailed,
    /// The package's signature does not match Oxbow's public key; it was not installed.
    #[error("the update is not signed with Oxbow's key")]
    UpdateNotSigned,
    /// The new version could not replace the installed app; the installed one is left as it was.
    #[error("could not install the update")]
    UpdateInstallFailed,
    /// Download or install was asked for without a version found (or downloaded) first.
    #[error("there is no update to download or install")]
    NoUpdatePending,
    /// The update preferences file could not be written.
    #[error("could not save the update preferences")]
    UpdatePreferencesIo {
        #[serde(skip)]
        #[source]
        source: std::io::Error,
    },
}

impl From<std::io::Error> for UpdateError {
    fn from(source: std::io::Error) -> Self {
        Self::UpdatePreferencesIo { source }
    }
}
