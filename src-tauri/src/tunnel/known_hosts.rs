//! Which SSH host keys Oxbow trusts: the user's `~/.ssh/known_hosts` (read only, shared with `ssh`) plus
//! Oxbow's own file in the app data dir, where the keys the user accepts in Oxbow go. Oxbow never writes the
//! user's file: accepting a key in a GUI should not change what the `ssh` command trusts.

use std::path::{Path, PathBuf};

use russh::keys::known_hosts::{check_known_hosts_path, learn_known_hosts_path};
use russh::keys::{Error as KeyError, HashAlg, PublicKey};

use super::TunnelError;

/// What the known hosts files say about a server's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyStatus {
    /// A file records this very key for the host.
    Known,
    /// No file records a key of this algorithm for the host.
    Unknown,
    /// A file records another key of the same algorithm for the host.
    Changed,
}

/// The two known hosts files. Cheap to clone: it holds paths, and reads the files on every check, so an
/// entry added with `ssh` meanwhile counts at once.
#[derive(Debug, Clone, Default)]
pub struct KnownHosts {
    user_file: Option<PathBuf>,
    app_file: Option<PathBuf>,
}

impl KnownHosts {
    /// `user_file` is read only; `app_file` is read and receives the keys trusted with [`Self::trust`].
    pub fn new(user_file: Option<PathBuf>, app_file: Option<PathBuf>) -> Self {
        Self {
            user_file,
            app_file,
        }
    }

    /// The user's `~/.ssh/known_hosts` and Oxbow's `app_file`.
    pub fn for_user(app_file: PathBuf) -> Self {
        let user_file = std::env::home_dir().map(|home| home.join(".ssh").join("known_hosts"));
        Self::new(user_file, Some(app_file))
    }

    /// What the files say about `key` for `host:port`. A changed key in any file wins over a match in
    /// another: a mismatch is never papered over. A file that cannot be read or parsed counts as having
    /// no entry, and is logged.
    pub fn check(&self, host: &str, port: u16, key: &PublicKey) -> HostKeyStatus {
        let mut status = HostKeyStatus::Unknown;
        for file in self.files() {
            match check_known_hosts_path(host, port, key, file) {
                Ok(true) => status = HostKeyStatus::Known,
                Ok(false) => {}
                Err(KeyError::KeyChanged { .. }) => return HostKeyStatus::Changed,
                Err(error) => log::warn!(
                    "could not read the known hosts file {}: {error}",
                    file.display()
                ),
            }
        }
        status
    }

    /// Records `public_key` (OpenSSH format, as [`TunnelError::SshUnknownHostKey`] carries it) as the key
    /// of `host:port` in Oxbow's file. A key already known is left alone; one that contradicts a recorded
    /// key is refused, so a mismatch can never be overridden from the app.
    pub fn trust(&self, host: &str, port: u16, public_key: &str) -> Result<(), TunnelError> {
        let failed = |message: String| TunnelError::SshKnownHosts { message };
        let Some(app_file) = self.app_file.as_deref() else {
            return Err(failed("Oxbow has no file for trusted host keys".into()));
        };
        let key = PublicKey::from_openssh(public_key)
            .map_err(|error| failed(format!("the host key is not valid: {error}")))?;
        match self.check(host, port, &key) {
            HostKeyStatus::Known => Ok(()),
            HostKeyStatus::Changed => Err(TunnelError::SshHostKeyMismatch {
                host: host.to_owned(),
                port,
                algorithm: key.algorithm().to_string(),
                fingerprint: fingerprint(&key),
            }),
            HostKeyStatus::Unknown => learn_known_hosts_path(host, port, &key, app_file)
                .map_err(|error| failed(error.to_string())),
        }
    }

    fn files(&self) -> impl Iterator<Item = &Path> {
        [self.user_file.as_deref(), self.app_file.as_deref()]
            .into_iter()
            .flatten()
    }
}

/// The SHA-256 fingerprint as `ssh` prints it (`SHA256:…`).
pub(super) fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Public keys only (from russh's own known_hosts tests); nothing here can log in anywhere.
    const KEY_A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
    const KEY_B: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G1sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X";

    fn key(openssh: &str) -> PublicKey {
        PublicKey::from_openssh(openssh).unwrap()
    }

    struct Files {
        dir: tempfile::TempDir,
    }

    impl Files {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }

        fn user(&self) -> PathBuf {
            self.dir.path().join("user_known_hosts")
        }

        fn app(&self) -> PathBuf {
            self.dir.path().join("oxbow/known_hosts")
        }

        fn known_hosts(&self) -> KnownHosts {
            KnownHosts::new(Some(self.user()), Some(self.app()))
        }
    }

    #[test]
    fn a_host_in_no_file_is_unknown() {
        let files = Files::new();

        let status = files.known_hosts().check("bastion", 22, &key(KEY_A));

        assert_eq!(status, HostKeyStatus::Unknown);
    }

    #[test]
    fn the_users_known_hosts_file_is_trusted() {
        let files = Files::new();
        std::fs::write(files.user(), format!("[bastion]:2222 {KEY_A}\n")).unwrap();

        let status = files.known_hosts().check("bastion", 2222, &key(KEY_A));

        assert_eq!(status, HostKeyStatus::Known);
    }

    #[test]
    fn another_key_of_the_same_algorithm_is_a_change() {
        let files = Files::new();
        std::fs::write(files.user(), format!("bastion {KEY_A}\n")).unwrap();

        let status = files.known_hosts().check("bastion", 22, &key(KEY_B));

        assert_eq!(status, HostKeyStatus::Changed);
    }

    #[test]
    fn a_change_in_one_file_wins_over_a_match_in_the_other() {
        let files = Files::new();
        std::fs::write(files.user(), format!("bastion {KEY_A}\n")).unwrap();
        std::fs::create_dir_all(files.app().parent().unwrap()).unwrap();
        std::fs::write(files.app(), format!("bastion {KEY_B}\n")).unwrap();

        let status = files.known_hosts().check("bastion", 22, &key(KEY_B));

        assert_eq!(status, HostKeyStatus::Changed);
    }

    #[test]
    fn trusting_a_key_writes_only_oxbows_file() {
        let files = Files::new();
        let known_hosts = files.known_hosts();

        known_hosts.trust("bastion", 2222, KEY_A).unwrap();

        assert_eq!(
            known_hosts.check("bastion", 2222, &key(KEY_A)),
            HostKeyStatus::Known
        );
        assert!(!files.user().exists());
    }

    #[test]
    fn trusting_twice_records_the_key_once() {
        let files = Files::new();
        let known_hosts = files.known_hosts();

        known_hosts.trust("bastion", 22, KEY_A).unwrap();
        known_hosts.trust("bastion", 22, KEY_A).unwrap();

        let contents = std::fs::read_to_string(files.app()).unwrap();
        assert_eq!(contents.lines().filter(|line| !line.is_empty()).count(), 1);
    }

    #[test]
    fn a_key_that_contradicts_a_recorded_one_cannot_be_trusted() {
        let files = Files::new();
        std::fs::write(files.user(), format!("bastion {KEY_A}\n")).unwrap();

        let result = files.known_hosts().trust("bastion", 22, KEY_B);

        assert!(
            matches!(result, Err(TunnelError::SshHostKeyMismatch { .. })),
            "{result:?}"
        );
        assert!(!files.app().exists());
    }

    #[test]
    fn a_malformed_key_is_refused() {
        let files = Files::new();

        let result = files.known_hosts().trust("bastion", 22, "not a key");

        assert!(matches!(result, Err(TunnelError::SshKnownHosts { .. })));
    }

    #[test]
    fn fingerprints_look_like_the_ones_ssh_prints() {
        assert!(fingerprint(&key(KEY_A)).starts_with("SHA256:"));
    }
}
