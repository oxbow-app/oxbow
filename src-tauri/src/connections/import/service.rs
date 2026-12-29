use serde::Serialize;

use crate::connections::import::{FoundConnection, ImportSource, PasswordState};
use crate::connections::{ConnectionService, ConnectionServiceError};

/// What an import saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub imported: usize,
    /// Imported connections whose password the source kept where Oxbow cannot read it.
    pub without_password: usize,
}

/// Saves each of `found` as a new connection (with the id `new_id` gives) and its secrets in the system's
/// credential store, then puts them in one group per source, named after it: an existing group of that name
/// gets them at its end, so importing again does not make a second one.
pub fn import(
    service: &ConnectionService<'_>,
    found: Vec<FoundConnection>,
    mut new_id: impl FnMut() -> String,
) -> Result<ImportOutcome, ConnectionServiceError> {
    let mut outcome = ImportOutcome::default();
    let mut by_source: Vec<(ImportSource, Vec<String>)> = Vec::new();
    for connection in found {
        let id = new_id();
        let mut config = connection.config;
        config.id = id.clone();
        service.save_connection(
            config,
            connection.secret.as_deref(),
            connection.ssh_secret.as_deref(),
        )?;
        outcome.imported += 1;
        if connection.password == PasswordState::Unreadable {
            outcome.without_password += 1;
        }
        match by_source
            .iter_mut()
            .find(|(source, _)| *source == connection.source)
        {
            Some((_, ids)) => ids.push(id),
            None => by_source.push((connection.source, vec![id])),
        }
    }
    for (source, ids) in by_source {
        service.add_to_group_named(source.group_name(), &new_id(), ids)?;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::ConnectionStore;
    use crate::domain::EngineKind;
    use crate::secrets::{InMemorySecretStore, SecretStore};

    fn found(source: ImportSource, name: &str, password: Option<&str>) -> FoundConnection {
        let mut found =
            FoundConnection::new(source, name.into(), name.into(), EngineKind::Postgres)
                .with_password(password.map(ToOwned::to_owned));
        found.config.host = "db".into();
        found.config.user = "app".into();
        found
    }

    #[test]
    fn imported_connections_get_their_passwords_and_a_group_per_source() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConnectionStore::new(dir.path().join("connections.json"));
        let secrets = InMemorySecretStore::new();
        let service = ConnectionService::new(&store, &secrets);
        let mut next = 0;
        let mut unreadable = found(ImportSource::DataGrip, "C", None);
        unreadable.password = PasswordState::Unreadable;

        let outcome = import(
            &service,
            vec![
                found(ImportSource::PgPass, "A", Some("pw")),
                unreadable,
                found(ImportSource::PgPass, "B", None),
            ],
            || {
                next += 1;
                format!("id{next}")
            },
        )
        .unwrap();

        assert_eq!(
            outcome,
            ImportOutcome {
                imported: 3,
                without_password: 1
            }
        );
        let saved = store.list().unwrap();
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[0].secret_ref.as_deref(), Some("connection:id1"));
        assert_eq!(
            secrets.get("connection:id1").unwrap().as_deref(),
            Some("pw")
        );
        assert_eq!(saved[2].secret_ref, None);
        let groups = store.layout().unwrap().groups;
        let names: Vec<(&str, &[String])> = groups
            .iter()
            .map(|group| (group.name.as_str(), group.connection_ids.as_slice()))
            .collect();
        assert_eq!(
            names,
            [
                ("pgpass", ["id1".to_owned(), "id3".to_owned()].as_slice()),
                ("DataGrip", ["id2".to_owned()].as_slice()),
            ]
        );
    }

    #[test]
    fn importing_again_adds_to_the_group_of_the_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConnectionStore::new(dir.path().join("connections.json"));
        let secrets = InMemorySecretStore::new();
        let service = ConnectionService::new(&store, &secrets);
        let mut next = 0;
        let mut ids = || {
            next += 1;
            format!("id{next}")
        };

        import(
            &service,
            vec![found(ImportSource::PgPass, "A", None)],
            &mut ids,
        )
        .unwrap();
        import(
            &service,
            vec![found(ImportSource::PgPass, "B", None)],
            &mut ids,
        )
        .unwrap();

        let groups = store.layout().unwrap().groups;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].connection_ids, ["id1", "id3"]);
    }
}
