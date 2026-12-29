//! Server administration against the compose databases: the process list with Cancel Query and Kill
//! Session, New Database… and Drop Database…, and users with their privileges. PostgreSQL logs in as `oxbow`
//! (a superuser), MySQL as `root` (password `oxbow`). Run with the servers up:
//!
//! `cargo test --all-features --test server_admin -- --ignored` (MariaDB: `OXBOW_MYSQL_TARGET=mariadb`)

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::sync::Arc;
use std::time::Duration;

use oxbow_lib::admin::{
    AdminError, AdminRefusal, AdminService, DatabaseChange, GrantScope, UserChange, UserRef,
};
use oxbow_lib::connections::{ConnectionService, ConnectionStore};
use oxbow_lib::domain::{ConnectionConfig, DriverError, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::RecordingSink;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, DriverRegistry, Session};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::SessionServices;

const PASSWORD: &str = "oxbow";

#[derive(Clone, Copy)]
enum Target {
    Postgres,
    MySql,
}

impl Target {
    fn engine(self) -> EngineKind {
        match self {
            Target::Postgres => EngineKind::Postgres,
            Target::MySql => mysql_target::engine(),
        }
    }

    fn connector(self) -> Arc<dyn Connector> {
        match self {
            Target::Postgres => Arc::new(PostgresConnector::new()),
            Target::MySql => Arc::new(mysql_target::connector()),
        }
    }

    fn config(self, id: &str, user: &str, read_only: bool) -> ConnectionConfig {
        let (port, admin) = match self {
            Target::Postgres => (54329, "oxbow"),
            Target::MySql => (mysql_target::port(), "root"),
        };
        ConnectionConfig {
            id: id.into(),
            name: "Integration administration".into(),
            engine: self.engine(),
            host: "localhost".into(),
            port,
            user: if user.is_empty() { admin } else { user }.into(),
            database: Some("oxbow".into()),
            tls: TlsMode::Prefer,
            ca_file: None,
            client_certificate: None,
            secret_ref: None,
            ssh: None,
            query_timeout_seconds: None,
            read_only,
        }
    }

    /// `SELECT` of a statement that sleeps for `seconds`.
    fn sleep_sql(self, seconds: u32) -> String {
        match self {
            Target::Postgres => format!("SELECT pg_sleep({seconds})"),
            Target::MySql => format!("SELECT SLEEP({seconds})"),
        }
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    target: Target,
    service: SessionServices,
}

impl Fixture {
    /// The saved connections `admin` (the administrator login) and `admin-ro` (the same, read only).
    fn new(target: Target) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let mut registry = DriverRegistry::default();
        registry.register(target.connector());
        let saved = ConnectionService::new(&connections, &*secrets);
        for (id, read_only) in [("admin", false), ("admin-ro", true)] {
            saved
                .save_connection(target.config(id, "", read_only), Some(PASSWORD), None)
                .unwrap();
        }
        let service = SessionServices::builder(
            Arc::new(registry),
            connections,
            secrets as Arc<dyn SecretStore>,
        )
        .build();
        Self {
            _dir: dir,
            target,
            service,
        }
    }

    fn admin(&self) -> AdminService<'_> {
        AdminService::new(&self.service.pool, &self.service.catalog)
    }

    /// A session outside the service, as another client of the server.
    async fn client(&self, user: &str, password: &str) -> Result<Box<dyn Session>, DriverError> {
        self.target
            .connector()
            .connect(&self.target.config("client", user, false), Some(password))
            .await
    }
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .map(drop)
}

/// The process id the server gave `session`.
async fn own_id(target: Target, session: &dyn Session) -> i64 {
    let sql = match target {
        Target::Postgres => "SELECT pg_backend_pid()::bigint",
        Target::MySql => "SELECT CONNECTION_ID()",
    };
    let sink = RecordingSink::default();
    session.execute(sql, &[], &sink).await.unwrap();
    let rows: Vec<_> = sink
        .events()
        .into_iter()
        .filter_map(|event| match event {
            oxbow_lib::drivers::contract::SinkEvent::Rows(rows) => Some(rows),
            oxbow_lib::drivers::contract::SinkEvent::Columns(_) => None,
        })
        .flatten()
        .collect();
    match &rows[0][0] {
        oxbow_lib::domain::Cell::Int(id) => *id,
        other => panic!("unexpected id {other:?}"),
    }
}

async fn a_running_query_is_listed_and_cancelled(target: Target) {
    let fx = Fixture::new(target);
    let window = fx.service.pool.open("admin").await.unwrap();
    let watcher = fx.admin().open_session(&window).await.unwrap();
    let client: Arc<dyn Session> = Arc::from(fx.client("", PASSWORD).await.unwrap());
    let client_id = own_id(target, &*client).await;
    let sleeper = Arc::clone(&client);
    let sleep_sql = target.sleep_sql(30);
    let sleeping = tokio::spawn(async move { run(&*sleeper, &sleep_sql).await });
    tokio::time::sleep(Duration::from_millis(500)).await;

    let list = fx.admin().processes(&watcher).await.unwrap();
    let listed = list
        .processes
        .iter()
        .find(|process| process.id == client_id)
        .cloned();
    fx.admin()
        .stop_process(
            &watcher,
            client_id,
            oxbow_lib::admin::StopProcess::CancelQuery,
        )
        .await
        .unwrap();
    let outcome = tokio::time::timeout(Duration::from_secs(10), sleeping)
        .await
        .expect("the cancelled query ends")
        .unwrap();
    let after = run(&*client, "SELECT 1").await;

    assert!(list.sees_all);
    let listed = listed.expect("the sleeping session is listed");
    assert!(
        listed
            .query
            .as_deref()
            .unwrap_or_default()
            .contains("SLEEP")
            || listed
                .query
                .as_deref()
                .unwrap_or_default()
                .contains("sleep"),
        "{listed:?}"
    );
    // MySQL's KILL QUERY makes SLEEP return 1 instead of failing; PostgreSQL fails the statement.
    if matches!(target, Target::Postgres) {
        assert!(outcome.is_err(), "{outcome:?}");
    }
    assert_eq!(after, Ok(()), "the session stays connected");
}

async fn a_killed_session_loses_its_connection(target: Target) {
    let fx = Fixture::new(target);
    let window = fx.service.pool.open("admin").await.unwrap();
    let watcher = fx.admin().open_session(&window).await.unwrap();
    let client = fx.client("", PASSWORD).await.unwrap();
    let client_id = own_id(target, &*client).await;

    fx.admin()
        .stop_process(
            &watcher,
            client_id,
            oxbow_lib::admin::StopProcess::KillSession,
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after = run(&*client, "SELECT 1").await;
    let listed = fx.admin().processes(&watcher).await.unwrap();

    assert!(after.is_err(), "{after:?}");
    assert!(
        listed
            .processes
            .iter()
            .all(|process| process.id != client_id)
    );
}

async fn a_database_is_created_and_dropped_but_never_the_current_one(target: Target) {
    let fx = Fixture::new(target);
    let window = fx.service.pool.open("admin").await.unwrap();
    let name = "admin_it_created";
    let drop = DatabaseChange::Drop { name: name.into() };
    let _ = fx.admin().apply_database_change(&window, &drop).await;

    let encoding = fx.admin().options(&window).unwrap().encodings[0].clone();
    fx.admin()
        .apply_database_change(
            &window,
            &DatabaseChange::Create {
                name: name.into(),
                owner: None,
                encoding: Some(encoding),
            },
        )
        .await
        .unwrap();
    let created = fx.service.catalog.list_databases(&window).await.unwrap();
    fx.admin()
        .apply_database_change(&window, &drop)
        .await
        .unwrap();
    let dropped = fx.service.catalog.list_databases(&window).await.unwrap();
    let current = fx
        .admin()
        .apply_database_change(
            &window,
            &DatabaseChange::Drop {
                name: "oxbow".into(),
            },
        )
        .await;

    assert!(created.iter().any(|database| database.name == name));
    assert!(dropped.iter().all(|database| database.name != name));
    assert!(matches!(
        current,
        Err(AdminError::Refused(AdminRefusal::CurrentDatabase))
    ));
}

async fn a_user_is_created_given_privileges_and_a_new_password(target: Target) {
    let fx = Fixture::new(target);
    let window = fx.service.pool.open("admin").await.unwrap();
    let session = fx.admin().open_session(&window).await.unwrap();
    let user = UserRef {
        name: "admin_it_user".into(),
        host: matches!(target, Target::MySql).then(|| "%".to_owned()),
    };
    let cleanup = match target {
        Target::Postgres => {
            "DROP OWNED BY admin_it_user; DROP ROLE IF EXISTS admin_it_user".to_owned()
        }
        Target::MySql => "DROP USER IF EXISTS 'admin_it_user'@'%'".to_owned(),
    };
    let root = fx.client("", PASSWORD).await.unwrap();
    for statement in cleanup.split("; ") {
        let _ = run(&*root, statement).await;
    }

    fx.admin()
        .apply_user_change(
            &session,
            &UserChange::Create {
                user: user.clone(),
                password: "first-pass".into(),
                read_only: true,
            },
        )
        .await
        .unwrap();
    let users = fx.admin().users(&session).await.unwrap();
    let read_only = fx.admin().user_grants(&session, &user).await.unwrap();
    let scope = GrantScope::Database {
        database: "oxbow".into(),
    };
    let privilege = match target {
        Target::Postgres => "CREATE",
        Target::MySql => "INSERT",
    };
    fx.admin()
        .apply_user_change(
            &session,
            &UserChange::Grant {
                user: user.clone(),
                scope: scope.clone(),
                privileges: vec![privilege.into()],
            },
        )
        .await
        .unwrap();
    let granted = fx.admin().user_grants(&session, &user).await.unwrap();
    fx.admin()
        .apply_user_change(
            &session,
            &UserChange::Revoke {
                user: user.clone(),
                scope: scope.clone(),
                privileges: vec![privilege.into()],
            },
        )
        .await
        .unwrap();
    let revoked = fx.admin().user_grants(&session, &user).await.unwrap();
    fx.admin()
        .apply_user_change(
            &session,
            &UserChange::SetPassword {
                user: user.clone(),
                password: "second-pass".into(),
            },
        )
        .await
        .unwrap();
    let logged_in = fx.client(&user.name, "second-pass").await.map(drop);
    for statement in cleanup.split("; ") {
        let _ = run(&*root, statement).await;
    }

    assert!(users.iter().any(|listed| listed.name == user.name));
    assert!(
        read_only
            .iter()
            .any(|grant| grant.privileges.iter().any(|p| p == "SELECT")),
        "{read_only:?}"
    );
    let has = |grants: &[oxbow_lib::admin::UserGrant]| {
        grants
            .iter()
            .any(|grant| grant.scope == scope && grant.privileges.iter().any(|p| p == privilege))
    };
    assert!(has(&granted), "{granted:?}");
    assert!(!has(&revoked), "{revoked:?}");
    assert_eq!(logged_in, Ok(()));
}

async fn a_read_only_connection_lists_processes_but_changes_nothing(target: Target) {
    let fx = Fixture::new(target);
    let window = fx.service.pool.open("admin-ro").await.unwrap();
    let session = fx.admin().open_session(&window).await.unwrap();

    let list = fx.admin().processes(&session).await;
    let kill = fx
        .admin()
        .stop_process(&session, 1, oxbow_lib::admin::StopProcess::KillSession)
        .await;
    let create = fx
        .admin()
        .apply_database_change(
            &window,
            &DatabaseChange::Create {
                name: "admin_it_never".into(),
                owner: None,
                encoding: None,
            },
        )
        .await;

    assert!(list.is_ok(), "{list:?}");
    assert!(matches!(kill, Err(AdminError::ReadOnly)));
    assert!(matches!(create, Err(AdminError::ReadOnly)));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_running_query_is_listed_and_cancelled() {
    a_running_query_is_listed_and_cancelled(Target::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_running_query_is_listed_and_cancelled() {
    a_running_query_is_listed_and_cancelled(Target::MySql).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_killed_session_loses_its_connection() {
    a_killed_session_loses_its_connection(Target::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_killed_session_loses_its_connection() {
    a_killed_session_loses_its_connection(Target::MySql).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_database_is_created_and_dropped_but_never_the_current_one() {
    a_database_is_created_and_dropped_but_never_the_current_one(Target::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_database_is_created_and_dropped_but_never_the_current_one() {
    a_database_is_created_and_dropped_but_never_the_current_one(Target::MySql).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_user_is_created_given_privileges_and_a_new_password() {
    a_user_is_created_given_privileges_and_a_new_password(Target::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_user_is_created_given_privileges_and_a_new_password() {
    a_user_is_created_given_privileges_and_a_new_password(Target::MySql).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn postgres_a_read_only_connection_lists_processes_but_changes_nothing() {
    a_read_only_connection_lists_processes_but_changes_nothing(Target::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn mysql_a_read_only_connection_lists_processes_but_changes_nothing() {
    a_read_only_connection_lists_processes_but_changes_nothing(Target::MySql).await;
}
