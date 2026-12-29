//! Testing a connection before saving it.

use crate::domain::DriverError;
use crate::sessions::*;

use super::fixture::*;

#[tokio::test]
async fn test_connection_uses_the_given_password() {
    let fx = Fixture::new();

    let result = fx
        .connector
        .test_connection(&config("new"), Some("wrong"), None)
        .await;

    assert!(matches!(
        result,
        Err(SessionError::Driver(
            DriverError::AuthenticationFailed { .. }
        ))
    ));
}

#[tokio::test]
async fn test_connection_without_a_password_uses_the_saved_one() {
    let fx = Fixture::new();
    fx.save("c1", Some("wrong"));

    let result = fx
        .connector
        .test_connection(&config("c1"), None, None)
        .await;

    assert!(matches!(
        result,
        Err(SessionError::Driver(
            DriverError::AuthenticationFailed { .. }
        ))
    ));
}

#[tokio::test]
async fn test_connection_prefers_the_given_password_over_the_saved_one() {
    let fx = Fixture::new();
    fx.save("c1", Some("wrong"));

    let result = fx
        .connector
        .test_connection(&config("c1"), Some("right"), None)
        .await;

    assert!(result.is_ok());
}

#[tokio::test]
async fn test_connection_does_not_open_a_session() {
    let fx = Fixture::new();

    fx.connector
        .test_connection(&config("c1"), None, None)
        .await
        .unwrap();

    assert!(fx.pool.list().is_empty());
}
