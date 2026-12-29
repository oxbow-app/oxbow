//! Opening, closing and switching sessions, and stopping what runs on them.

use std::sync::Arc;

use tokio::sync::Notify;

use crate::connections::ConnectionService;
use crate::domain::{ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, SinkFlow};
use crate::secrets::SecretStore;
use crate::sessions::*;

use super::fixture::*;

#[tokio::test]
async fn opening_a_saved_connection_lists_the_session() {
    let fx = Fixture::new();
    fx.save("c1", Some("secret"));

    let session_id = fx.pool.open("c1").await.unwrap();

    assert_eq!(
        fx.pool.list(),
        vec![OpenSessionInfo {
            session_id,
            connection_id: "c1".into()
        }]
    );
}

#[tokio::test]
async fn each_open_gets_a_new_session_id() {
    let fx = Fixture::new();
    fx.save("c1", None);

    let first = fx.pool.open("c1").await.unwrap();
    let second = fx.pool.open("c1").await.unwrap();

    assert_ne!(first, second);
}

#[tokio::test]
async fn opening_an_unknown_connection_fails() {
    let fx = Fixture::new();

    let result = fx.pool.open("zzz").await;

    assert!(matches!(
        result,
        Err(SessionError::ConnectionNotFound { connection_id }) if connection_id == "zzz"
    ));
}

#[tokio::test]
async fn opening_uses_the_saved_password() {
    let fx = Fixture::new();
    fx.save("c1", Some("wrong"));

    let result = fx.pool.open("c1").await;

    assert!(matches!(
        result,
        Err(SessionError::Driver(
            DriverError::AuthenticationFailed { .. }
        ))
    ));
}

#[tokio::test]
async fn an_unregistered_engine_is_unsupported() {
    let fx = Fixture::new();
    let mut mysql = config("m1");
    mysql.engine = EngineKind::MySql;
    ConnectionService::new(&fx.connections, &*fx.secrets)
        .save_connection(mysql, None, None)
        .unwrap();

    let result = fx.pool.open("m1").await;

    assert!(matches!(
        result,
        Err(SessionError::Driver(DriverError::UnsupportedEngine { .. }))
    ));
}

#[tokio::test]
async fn a_closed_session_is_no_longer_usable() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    fx.pool.close(&session_id).await.unwrap();

    assert!(fx.pool.list().is_empty());
    assert!(matches!(
        fx.catalog.schema(&session_id).await,
        Err(SessionError::SessionNotFound { .. })
    ));
}

#[tokio::test]
async fn closing_an_unknown_session_fails() {
    let fx = Fixture::new();

    let result = fx.pool.close("session-404").await;

    assert!(matches!(result, Err(SessionError::SessionNotFound { .. })));
}

#[tokio::test]
async fn closing_a_connection_closes_only_its_sessions() {
    let fx = Fixture::new();
    fx.save("c1", None);
    fx.save("c2", None);
    fx.pool.open("c1").await.unwrap();
    fx.pool.open("c1").await.unwrap();
    let kept = fx.pool.open("c2").await.unwrap();

    fx.pool.close_for_connection("c1").await;

    assert_eq!(
        fx.pool.list(),
        vec![OpenSessionInfo {
            session_id: kept,
            connection_id: "c2".into()
        }]
    );
}

#[tokio::test]
async fn a_window_that_loads_again_closes_only_the_sessions_it_opened() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let switched = fx.pool.open_for_window("c1", "main").await.unwrap();
    let switched = fx.pool.switch_database(&switched, "other").await.unwrap();
    fx.pool.open_for_window("c1", "main").await.unwrap();
    let other_window = fx.pool.open_for_window("c1", "second").await.unwrap();
    let agent = fx.pool.open("c1").await.unwrap();

    for id in fx.pool.owned_by("main") {
        fx.pool.close(&id).await.unwrap();
    }

    let left: Vec<String> = fx
        .pool
        .list()
        .into_iter()
        .map(|info| info.session_id)
        .collect();
    assert!(!left.contains(&switched), "a switch keeps the owner");
    assert_eq!(left.len(), 2);
    assert!(left.contains(&other_window) && left.contains(&agent));
}

#[tokio::test]
async fn deleting_a_connection_closes_its_sessions_and_removes_its_secret() {
    let fx = Fixture::new();
    fx.save("c1", Some("secret"));
    let session_id = fx.pool.open("c1").await.unwrap();

    fx.pool.delete_connection("c1").await.unwrap();

    assert!(fx.pool.list().is_empty());
    assert!(fx.connections.get("c1").unwrap().is_none());
    assert_eq!(fx.secrets.get("connection:c1").unwrap(), None);
    assert!(matches!(
        fx.pool.cancel(&session_id).await,
        Err(SessionError::SessionNotFound { .. })
    ));
}

#[tokio::test]
async fn switching_database_returns_a_new_session_and_closes_the_old_one() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let old = fx.pool.open("c1").await.unwrap();

    let new = fx.pool.switch_database(&old, "other").await.unwrap();

    assert_ne!(new, old);
    let open: Vec<OpenSessionInfo> = fx.pool.list();
    assert_eq!(
        open,
        [OpenSessionInfo {
            session_id: new,
            connection_id: "c1".into()
        }]
    );
}

#[tokio::test]
async fn switching_database_frees_the_results_of_the_old_session() {
    let fx = Fixture::new();
    let (old, run) = open_and_run(&fx).await;

    fx.pool.switch_database(&old, "other").await.unwrap();

    assert!(fx.runner.fetch_page(&run.result_id, 0, None).is_err());
}

#[tokio::test]
async fn switching_database_connects_to_the_chosen_database() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let old = fx.pool.open("c1").await.unwrap();

    let new = fx.pool.switch_database(&old, "other").await.unwrap();

    let databases = fx.catalog.list_databases(&new).await.unwrap();
    let current: Vec<&str> = databases
        .iter()
        .filter(|database| database.is_current)
        .map(|database| database.name.as_str())
        .collect();
    assert_eq!(current, ["other"]);
}

#[tokio::test]
async fn switching_database_leaves_the_saved_connection_unchanged() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let old = fx.pool.open("c1").await.unwrap();

    fx.pool.switch_database(&old, "other").await.unwrap();

    let saved = fx.connections.get("c1").unwrap().unwrap();
    assert_eq!(saved.database, None);
}

#[tokio::test]
async fn a_failed_switch_keeps_the_old_session_open() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let old = fx.pool.open("c1").await.unwrap();

    let result = fx.pool.switch_database(&old, "missing").await;

    assert!(matches!(result, Err(SessionError::Driver(_))));
    assert!(fx.catalog.schema(&old).await.is_ok());
}

#[tokio::test]
async fn switching_an_unknown_session_fails() {
    let fx = Fixture::new();

    let result = fx.pool.switch_database("session-99", "other").await;

    assert!(matches!(result, Err(SessionError::SessionNotFound { .. })));
}

/// Signals the first batch of rows so the test can act while the statement streams.
#[derive(Default)]
struct FirstBatchSink {
    first_batch: Notify,
}

impl BatchSink for FirstBatchSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.first_batch.notify_one();
        Ok(SinkFlow::Continue)
    }
}

#[tokio::test]
async fn cancel_stops_a_statement_while_it_streams() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();
    let sink = Arc::new(FirstBatchSink::default());

    // The statement holds the session exclusively; the cancel must still get through.
    let (result, cancelled) = tokio::join!(
        fx.runner.run(
            &session_id,
            "select * from items",
            &[],
            None,
            Arc::clone(&sink) as Arc<dyn BatchSink>,
            Arc::new(|_| {})
        ),
        async {
            sink.first_batch.notified().await;
            fx.pool.cancel(&session_id).await
        }
    );

    cancelled.unwrap();
    assert!(matches!(
        result,
        Err(SessionError::Driver(DriverError::Cancelled))
    ));
}

#[tokio::test]
async fn closing_a_session_while_it_streams_cancels_the_statement() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();
    let sink = Arc::new(FirstBatchSink::default());

    let (result, closed) = tokio::join!(
        fx.runner.run(
            &session_id,
            "select * from items",
            &[],
            None,
            Arc::clone(&sink) as Arc<dyn BatchSink>,
            Arc::new(|_| {})
        ),
        async {
            sink.first_batch.notified().await;
            fx.pool.close(&session_id).await
        }
    );

    closed.unwrap();
    assert!(matches!(
        result,
        Err(SessionError::Driver(DriverError::Cancelled))
    ));
}
