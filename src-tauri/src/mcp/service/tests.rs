use crate::domain::{ConnectionConfig, DriverError, EngineKind};
use crate::mcp::access::{ChangesAccess, ConnectionAccess, QueryAccess};
use crate::mcp::activity::ActivityResult;
use crate::mcp::open_query;
use crate::sessions::SessionError;

use super::definitions::{
    execute_statement_definition, propose_changes_definition, tool_definitions,
};
use super::outcome::Refusal;
use super::permissions::Needs;
use super::write_tools::window_database;

const READ_ONLY: ConnectionAccess = ConnectionAccess {
    schema: true,
    queries: QueryAccess::ReadOnly,
    changes: ChangesAccess::Off,
    editor: false,
};

#[test]
fn a_cancelled_query_asks_the_agent_to_check_with_the_user() {
    let refusal = Refusal::from(SessionError::Driver(DriverError::Cancelled));

    assert!(matches!(refusal.result, ActivityResult::Error));
    assert!(
        refusal
            .message
            .contains("Ask the user before you run it again")
    );
}

#[test]
fn every_tool_is_listed_whatever_is_shared() {
    let names: Vec<String> = tool_definitions()
        .as_array()
        .into_iter()
        .flatten()
        .chain(
            [
                execute_statement_definition(),
                propose_changes_definition(),
                open_query::definition(),
            ]
            .iter(),
        )
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(names.len(), 8);
    assert!(names.contains(&"execute_statement".to_owned()));
    assert!(names.contains(&"propose_changes".to_owned()));
    assert!(names.contains(&"open_query".to_owned()));
}

#[test]
fn a_sqlite_file_is_no_database_the_window_must_be_on() {
    let sqlite = ConnectionConfig {
        id: "c1".into(),
        name: "Shop".into(),
        engine: EngineKind::Sqlite,
        host: String::new(),
        port: 0,
        user: String::new(),
        database: Some("/data/shop.db".into()),
        tls: crate::domain::TlsMode::Disable,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    };
    assert_eq!(window_database(&sqlite), None);
    let postgres = ConnectionConfig {
        engine: EngineKind::Postgres,
        database: Some("shop".into()),
        ..sqlite
    };
    assert_eq!(window_database(&postgres).as_deref(), Some("shop"));
}

#[test]
fn a_refused_read_names_the_setting_that_allows_it() {
    let schema_only = ConnectionAccess {
        queries: QueryAccess::Off,
        ..READ_ONLY
    };
    assert!(!Needs::Reads.allowed_by(&schema_only));
    let refusal = Needs::Reads.refusal("Bookshop", &schema_only, false);
    assert!(
        refusal.contains("`Bookshop` does not let agents run queries"),
        "{refusal}"
    );
    assert!(refusal.contains("set Queries to Read Only"), "{refusal}");
    assert!(refusal.contains("Agent Activity tab"), "{refusal}");
}

#[test]
fn a_refused_write_points_to_proposals_when_the_connection_takes_them() {
    let with_review = ConnectionAccess {
        changes: ChangesAccess::ReviewInOxbow,
        editor: false,
        ..READ_ONLY
    };
    let refusal = Needs::Writes.refusal("Bookshop", &with_review, false);
    assert!(refusal.contains("set Queries to Read & Write"), "{refusal}");
    assert!(refusal.contains("propose_changes"), "{refusal}");
    assert!(
        !Needs::Writes
            .refusal("Bookshop", &READ_ONLY, false)
            .contains("propose_changes")
    );
}

#[test]
fn a_refused_write_on_a_protected_connection_names_no_setting_and_points_to_proposals() {
    let with_review = ConnectionAccess {
        changes: ChangesAccess::ReviewInOxbow,
        editor: false,
        ..READ_ONLY
    };
    let refusal = Needs::Writes.refusal("Shop", &with_review, true);
    assert!(refusal.contains("is protected in Oxbow"), "{refusal}");
    assert!(!refusal.contains("Read & Write"), "{refusal}");
    assert!(refusal.contains("propose_changes"), "{refusal}");
    assert!(
        !Needs::Writes
            .refusal("Shop", &READ_ONLY, true)
            .contains("propose_changes")
    );
}

#[test]
fn a_refused_proposal_names_review_in_oxbow() {
    assert!(!Needs::Proposals.allowed_by(&READ_ONLY));
    assert!(
        Needs::Proposals
            .refusal("Bookshop", &READ_ONLY, false)
            .contains("set Changes to Review in Oxbow")
    );
}

#[test]
fn the_editor_is_refused_on_a_protected_connection_whatever_its_sharing_says() {
    let with_editor = ConnectionAccess {
        editor: true,
        ..READ_ONLY
    };
    assert!(Needs::Editor.allowed_by(&with_editor));
    assert!(Needs::Editor.never_when_protected());
    let refusal = Needs::Editor.refusal("Shop", &with_editor, true);
    assert!(refusal.contains("is protected"), "{refusal}");
    assert!(!refusal.contains("turn on"), "{refusal}");
    assert!(
        Needs::Editor
            .refusal("Shop", &READ_ONLY, false)
            .contains("turn on Open in Editor")
    );
}
