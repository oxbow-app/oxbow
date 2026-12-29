use serde::Serialize;

use crate::connections::{ConnectionLayout, ConnectionStore, ConnectionStoreError};
use crate::domain::ConnectionConfig;
use crate::secrets::{SecretError, SecretStore};

/// Why a connection use case failed. Wraps the lower-level errors, which carry no secrets.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(untagged)]
pub enum ConnectionServiceError {
    #[error(transparent)]
    Store(#[from] ConnectionStoreError),
    #[error(transparent)]
    Secret(#[from] SecretError),
}

/// Saves and removes connections together with their passwords.
///
/// The config goes to the JSON store and the password to the secret store; the config only keeps a reference.
pub struct ConnectionService<'a> {
    connections: &'a ConnectionStore,
    secrets: &'a dyn SecretStore,
}

impl<'a> ConnectionService<'a> {
    /// Ties a connection store to a secret store.
    pub fn new(connections: &'a ConnectionStore, secrets: &'a dyn SecretStore) -> Self {
        Self {
            connections,
            secrets,
        }
    }

    /// Saved connections.
    pub fn list_connections(&self) -> Result<Vec<ConnectionConfig>, ConnectionServiceError> {
        Ok(self.connections.list()?)
    }

    /// Saves `config` with its database `password` and its SSH secret (`ssh_secret`: the SSH password or
    /// the key passphrase).
    ///
    /// The `secret_ref`s it carries are ignored: the references are always `connection:<id>` and
    /// `ssh-tunnel:<id>`, derived here, so the frontend can never point a connection at another
    /// connection's secret. For each secret: a value is stored under its reference and the reference is
    /// set; an empty value deletes it; `None` keeps what was saved (the SSH secret only while the SSH
    /// authentication method stays the same kind: a password is not a passphrase). A tunnel that takes no
    /// secret (ssh-agent), or no tunnel, deletes the saved SSH secret.
    pub fn save_connection(
        &self,
        mut config: ConnectionConfig,
        password: Option<&str>,
        ssh_secret: Option<&str>,
    ) -> Result<(), ConnectionServiceError> {
        let saved = self.connections.get(&config.id)?;
        config.secret_ref = self.apply_secret(
            &secret_ref_for(&config.id),
            password,
            saved
                .as_ref()
                .is_some_and(|saved| saved.secret_ref.is_some()),
        )?;
        self.apply_ssh_secret(&mut config, saved.as_ref(), ssh_secret)?;
        self.connections.save(config)?;
        Ok(())
    }

    /// Stores, deletes or keeps one secret, and returns the reference the config should carry.
    fn apply_secret(
        &self,
        reference: &str,
        secret: Option<&str>,
        keep_saved: bool,
    ) -> Result<Option<String>, ConnectionServiceError> {
        match secret {
            None => Ok(keep_saved.then(|| reference.to_owned())),
            Some("") => {
                self.secrets.delete(reference)?;
                Ok(None)
            }
            Some(secret) => {
                self.secrets.set(reference, secret)?;
                Ok(Some(reference.to_owned()))
            }
        }
    }

    fn apply_ssh_secret(
        &self,
        config: &mut ConnectionConfig,
        saved: Option<&ConnectionConfig>,
        ssh_secret: Option<&str>,
    ) -> Result<(), ConnectionServiceError> {
        let reference = ssh_secret_ref_for(&config.id);
        let saved_ssh = saved
            .and_then(|saved| saved.ssh.as_ref())
            .filter(|ssh| ssh.secret_ref.is_some());
        let Some(ssh) = config.ssh.as_mut().filter(|ssh| ssh.auth.takes_secret()) else {
            if saved_ssh.is_some() {
                self.secrets.delete(&reference)?;
            }
            if let Some(ssh) = config.ssh.as_mut() {
                ssh.secret_ref = None;
            }
            return Ok(());
        };
        let same_kind = saved_ssh.is_some_and(|saved| saved.auth.same_kind(&ssh.auth));
        if ssh_secret.is_none() && saved_ssh.is_some() && !same_kind {
            self.secrets.delete(&reference)?;
        }
        ssh.secret_ref = self.apply_secret(&reference, ssh_secret, same_kind)?;
        Ok(())
    }

    /// Appends the connections `ids` to the group named `name`, creating it as `group_id` when there is none.
    pub fn add_to_group_named(
        &self,
        name: &str,
        group_id: &str,
        ids: Vec<String>,
    ) -> Result<(), ConnectionServiceError> {
        Ok(self.connections.add_to_group_named(name, group_id, ids)?)
    }

    /// Saves a copy of connection `id` as `copy_id` named `name`, with its own copies of the password and the
    /// SSH secret, and returns it; `None` when there is no connection `id`. The copy starts with nothing else
    /// of the original (MCP sharing, saved queries, open tabs).
    pub fn duplicate_connection(
        &self,
        id: &str,
        copy_id: &str,
        name: &str,
    ) -> Result<Option<ConnectionConfig>, ConnectionServiceError> {
        let Some(original) = self.connections.get(id)? else {
            return Ok(None);
        };
        let password = self.password_for(id)?;
        let ssh_secret = self.ssh_secret_for(&original)?;
        let mut copy = original;
        copy.id = copy_id.to_owned();
        copy.name = name.to_owned();
        copy.secret_ref = None;
        if let Some(ssh) = copy.ssh.as_mut() {
            ssh.secret_ref = None;
        }
        self.save_connection(copy, password.as_deref(), ssh_secret.as_deref())?;
        self.connections.place_copy_after(id, copy_id)?;
        Ok(self.connections.get(copy_id)?)
    }

    /// How the connection list is arranged: its top-level order and its groups.
    pub fn layout(&self) -> Result<ConnectionLayout, ConnectionServiceError> {
        Ok(self.connections.layout()?)
    }

    /// Replaces the arrangement of the connection list (top-level order, groups, folding and members).
    pub fn save_layout(&self, layout: ConnectionLayout) -> Result<(), ConnectionServiceError> {
        self.connections.save_layout(layout)?;
        Ok(())
    }

    /// Removes the connection and its secrets. Unknown ids succeed.
    pub fn delete_connection(&self, id: &str) -> Result<(), ConnectionServiceError> {
        // The derived references are the only ones `save_connection` ever writes.
        // Secrets first: a failed secret delete leaves the connection visible so the user can retry.
        self.secrets.delete(&secret_ref_for(id))?;
        self.secrets.delete(&ssh_secret_ref_for(id))?;
        self.connections.delete(id)?;
        Ok(())
    }

    /// The saved SSH password or key passphrase for `config`'s tunnel: the one saved for the connection
    /// with the same id, as long as its SSH authentication method is the same kind as `config`'s (so an
    /// edited connection being tested does not send a password as a passphrase).
    pub fn ssh_secret_for(
        &self,
        config: &ConnectionConfig,
    ) -> Result<Option<String>, ConnectionServiceError> {
        let Some(ssh) = config.ssh.as_ref().filter(|ssh| ssh.auth.takes_secret()) else {
            return Ok(None);
        };
        let Some(saved) = self.connections.get(&config.id)? else {
            return Ok(None);
        };
        let Some(saved_ssh) = saved.ssh else {
            return Ok(None);
        };
        let Some(reference) = saved_ssh
            .secret_ref
            .filter(|_| saved_ssh.auth.same_kind(&ssh.auth))
        else {
            return Ok(None);
        };
        Ok(self.secrets.get(&reference)?)
    }

    /// The saved SSH secret of connection `id`, for the connection form.
    pub fn saved_ssh_secret(&self, id: &str) -> Result<Option<String>, ConnectionServiceError> {
        match self.connections.get(id)? {
            Some(config) => self.ssh_secret_for(&config),
            None => Ok(None),
        }
    }

    /// The saved password of connection `id`, if it has one.
    pub fn password_for(&self, id: &str) -> Result<Option<String>, ConnectionServiceError> {
        let Some(config) = self.connections.get(id)? else {
            return Ok(None);
        };
        let Some(reference) = config.secret_ref else {
            return Ok(None);
        };
        Ok(self.secrets.get(&reference)?)
    }
}

fn secret_ref_for(id: &str) -> String {
    format!("connection:{id}")
}

/// A prefix of its own, so no connection id can make it collide with a `connection:` reference.
fn ssh_secret_ref_for(id: &str) -> String {
    format!("ssh-tunnel:{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::ConnectionGroup;
    use crate::domain::{EngineKind, SshAuth, SshTunnelConfig, TlsMode};
    use crate::secrets::InMemorySecretStore;

    fn config(id: &str) -> ConnectionConfig {
        ConnectionConfig {
            id: id.into(),
            name: "Local".into(),
            engine: EngineKind::MySql,
            host: "localhost".into(),
            port: 3306,
            user: "root".into(),
            database: None,
            tls: TlsMode::default(),
            ca_file: None,
            client_certificate: None,
            secret_ref: None,
            ssh: None,
            query_timeout_seconds: None,
            read_only: false,
        }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        connections: ConnectionStore,
        secrets: InMemorySecretStore,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let connections = ConnectionStore::new(dir.path().join("connections.json"));
            Self {
                dir,
                connections,
                secrets: InMemorySecretStore::new(),
            }
        }

        fn service(&self) -> ConnectionService<'_> {
            ConnectionService::new(&self.connections, &self.secrets)
        }
    }

    #[test]
    fn a_duplicate_stays_in_the_group_of_its_original() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(config("c1"), None, None)
            .unwrap();
        let group = ConnectionGroup {
            id: "g".into(),
            name: "Work".into(),
            collapsed: true,
            connection_ids: vec!["c1".into()],
        };
        fx.service()
            .save_layout(ConnectionLayout {
                order: Vec::new(),
                groups: vec![group],
            })
            .unwrap();

        fx.service()
            .duplicate_connection("c1", "c2", "Copy")
            .unwrap()
            .unwrap();

        let groups = fx.service().layout().unwrap().groups;
        assert_eq!(groups[0].connection_ids, ["c1", "c2"]);
    }

    #[test]
    fn a_duplicate_gets_its_own_id_name_and_copies_of_the_secrets() {
        let fx = Fixture::new();
        let mut original = config("c1");
        original.ssh = Some(SshTunnelConfig {
            host: "bastion".into(),
            port: 22,
            user: "me".into(),
            auth: SshAuth::Password,
            secret_ref: None,
        });
        fx.service()
            .save_connection(original, Some("hunter2"), Some("ssh-pass"))
            .unwrap();

        let copy = fx
            .service()
            .duplicate_connection("c1", "c2", "Local copy")
            .unwrap()
            .unwrap();

        assert_eq!((copy.id.as_str(), copy.name.as_str()), ("c2", "Local copy"));
        assert_eq!(copy.secret_ref.as_deref(), Some("connection:c2"));
        assert_eq!(
            fx.service().password_for("c2").unwrap().as_deref(),
            Some("hunter2")
        );
        assert_eq!(
            fx.service().saved_ssh_secret("c2").unwrap().as_deref(),
            Some("ssh-pass")
        );
        // Deleting the copy leaves the original's secrets alone.
        fx.service().delete_connection("c2").unwrap();
        assert_eq!(
            fx.service().password_for("c1").unwrap().as_deref(),
            Some("hunter2")
        );
    }

    #[test]
    fn duplicating_an_unknown_connection_is_none() {
        let fx = Fixture::new();

        assert_eq!(
            fx.service()
                .duplicate_connection("nope", "c2", "x")
                .unwrap(),
            None
        );
        assert!(fx.service().list_connections().unwrap().is_empty());
    }

    #[test]
    fn saving_with_a_password_stores_it_in_the_secret_store() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();

        assert_eq!(
            fx.secrets.get("connection:c1").unwrap().as_deref(),
            Some("hunter2")
        );
    }

    #[test]
    fn saving_with_a_password_sets_the_secret_ref() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();

        let saved = fx.connections.get("c1").unwrap().unwrap();
        assert_eq!(saved.secret_ref.as_deref(), Some("connection:c1"));
    }

    #[test]
    fn the_password_never_appears_in_the_json_file() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();

        let contents = std::fs::read_to_string(fx.dir.path().join("connections.json")).unwrap();
        assert!(!contents.contains("hunter2"));
    }

    #[test]
    fn saving_without_a_password_keeps_the_existing_secret() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();
        let mut renamed = fx.connections.get("c1").unwrap().unwrap();
        renamed.name = "Renamed".into();
        service.save_connection(renamed, None, None).unwrap();

        assert_eq!(
            service.password_for("c1").unwrap().as_deref(),
            Some("hunter2")
        );
    }

    #[test]
    fn saving_without_a_password_or_secret_ref_keeps_the_saved_reference() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();
        let mut edited = config("c1");
        edited.name = "Renamed".into();
        edited.secret_ref = None;
        service.save_connection(edited, None, None).unwrap();

        assert_eq!(
            service.password_for("c1").unwrap().as_deref(),
            Some("hunter2")
        );
    }

    #[test]
    fn a_foreign_secret_ref_sent_by_the_frontend_is_ignored() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("victim"), Some("hunter2"), None)
            .unwrap();
        let mut intruder = config("intruder");
        intruder.secret_ref = Some("connection:victim".into());
        service.save_connection(intruder, None, None).unwrap();

        assert_eq!(service.password_for("intruder").unwrap(), None);
    }

    #[test]
    fn a_foreign_secret_ref_is_replaced_by_the_derived_one_when_saving_a_password() {
        let fx = Fixture::new();
        let mut edited = config("c1");
        edited.secret_ref = Some("connection:other".into());
        fx.service()
            .save_connection(edited, Some("hunter2"), None)
            .unwrap();

        let saved = fx.connections.get("c1").unwrap().unwrap();
        assert_eq!(saved.secret_ref.as_deref(), Some("connection:c1"));
    }

    #[test]
    fn an_empty_password_deletes_the_saved_one() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();

        service
            .save_connection(config("c1"), Some(""), None)
            .unwrap();

        assert_eq!(service.password_for("c1").unwrap(), None);
        assert_eq!(fx.secrets.get("connection:c1").unwrap(), None);
    }

    #[test]
    fn password_for_a_connection_without_a_secret_is_none() {
        let fx = Fixture::new();
        let service = fx.service();
        service.save_connection(config("c1"), None, None).unwrap();

        assert_eq!(service.password_for("c1").unwrap(), None);
    }

    #[test]
    fn password_for_an_unknown_connection_is_none() {
        let fx = Fixture::new();

        assert_eq!(fx.service().password_for("zzz").unwrap(), None);
    }

    #[test]
    fn deleting_a_connection_removes_its_secret() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();
        service.delete_connection("c1").unwrap();

        assert_eq!(fx.secrets.get("connection:c1").unwrap(), None);
    }

    #[test]
    fn deleting_a_connection_removes_it_from_the_list() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(config("c1"), Some("hunter2"), None)
            .unwrap();
        service.delete_connection("c1").unwrap();

        assert!(service.list_connections().unwrap().is_empty());
    }

    fn tunneled(id: &str, auth: SshAuth) -> ConnectionConfig {
        let mut config = config(id);
        config.ssh = Some(SshTunnelConfig {
            host: "bastion".into(),
            port: 22,
            user: "deploy".into(),
            auth,
            secret_ref: None,
        });
        config
    }

    fn key_auth() -> SshAuth {
        SshAuth::PrivateKey {
            key_file: "/keys/id_ed25519".into(),
        }
    }

    #[test]
    fn the_ssh_secret_goes_to_the_secret_store_under_its_own_reference() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(
                tunneled("c1", SshAuth::Password),
                Some("db-pass"),
                Some("ssh-pass"),
            )
            .unwrap();

        let saved = fx.connections.get("c1").unwrap().unwrap();
        assert_eq!(
            saved.ssh.unwrap().secret_ref.as_deref(),
            Some("ssh-tunnel:c1")
        );
        assert_eq!(
            fx.secrets.get("ssh-tunnel:c1").unwrap().as_deref(),
            Some("ssh-pass")
        );
        assert_eq!(
            fx.secrets.get("connection:c1").unwrap().as_deref(),
            Some("db-pass")
        );
    }

    #[test]
    fn the_ssh_secret_never_appears_in_the_json_file() {
        let fx = Fixture::new();
        fx.service()
            .save_connection(tunneled("c1", key_auth()), None, Some("passphrase-123"))
            .unwrap();

        let contents = std::fs::read_to_string(fx.dir.path().join("connections.json")).unwrap();
        assert!(!contents.contains("passphrase-123"));
    }

    #[test]
    fn saving_without_an_ssh_secret_keeps_the_saved_one_for_the_same_method() {
        let fx = Fixture::new();
        let service = fx.service();
        let config = tunneled("c1", key_auth());
        service
            .save_connection(config.clone(), None, Some("passphrase"))
            .unwrap();

        service.save_connection(config.clone(), None, None).unwrap();

        assert_eq!(
            service.ssh_secret_for(&config).unwrap().as_deref(),
            Some("passphrase")
        );
    }

    #[test]
    fn switching_the_ssh_method_drops_the_saved_secret() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(tunneled("c1", SshAuth::Password), None, Some("ssh-pass"))
            .unwrap();

        let as_key = tunneled("c1", key_auth());
        service.save_connection(as_key.clone(), None, None).unwrap();

        assert_eq!(service.ssh_secret_for(&as_key).unwrap(), None);
        assert_eq!(fx.secrets.get("ssh-tunnel:c1").unwrap(), None);
    }

    #[test]
    fn a_saved_password_is_not_offered_as_a_passphrase_while_testing_an_edit() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(tunneled("c1", SshAuth::Password), None, Some("ssh-pass"))
            .unwrap();

        let edited = tunneled("c1", key_auth());

        assert_eq!(service.ssh_secret_for(&edited).unwrap(), None);
    }

    #[test]
    fn switching_to_ssh_agent_or_removing_the_tunnel_deletes_the_ssh_secret() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(tunneled("c1", SshAuth::Password), None, Some("ssh-pass"))
            .unwrap();

        service
            .save_connection(tunneled("c1", SshAuth::Agent), None, None)
            .unwrap();

        assert_eq!(fx.secrets.get("ssh-tunnel:c1").unwrap(), None);
        let saved = fx.connections.get("c1").unwrap().unwrap();
        assert_eq!(saved.ssh.unwrap().secret_ref, None);
    }

    #[test]
    fn an_empty_ssh_secret_deletes_the_saved_one() {
        let fx = Fixture::new();
        let service = fx.service();
        let config = tunneled("c1", key_auth());
        service
            .save_connection(config.clone(), None, Some("passphrase"))
            .unwrap();

        service
            .save_connection(config.clone(), None, Some(""))
            .unwrap();

        assert_eq!(service.saved_ssh_secret("c1").unwrap(), None);
    }

    #[test]
    fn a_foreign_ssh_secret_ref_sent_by_the_frontend_is_ignored() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(
                tunneled("victim", SshAuth::Password),
                None,
                Some("ssh-pass"),
            )
            .unwrap();
        let mut intruder = tunneled("intruder", SshAuth::Password);
        if let Some(ssh) = intruder.ssh.as_mut() {
            ssh.secret_ref = Some("ssh-tunnel:victim".into());
        }
        service.save_connection(intruder, None, None).unwrap();

        assert_eq!(service.saved_ssh_secret("intruder").unwrap(), None);
    }

    #[test]
    fn deleting_a_connection_removes_its_ssh_secret() {
        let fx = Fixture::new();
        let service = fx.service();
        service
            .save_connection(tunneled("c1", SshAuth::Password), None, Some("ssh-pass"))
            .unwrap();

        service.delete_connection("c1").unwrap();

        assert_eq!(fx.secrets.get("ssh-tunnel:c1").unwrap(), None);
    }
}
