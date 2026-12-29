//! Wire fixtures of the data search commands (see `commands::fixtures`): a sample of every type they send, as
//! Rust serializes it, for the TypeScript types to be checked against.

use crate::commands::check_fixture;
use crate::domain::DriverError;

use super::{SearchEvent, SearchSummary, SearchTable, SkipReason};

fn table(name: &str) -> SearchTable {
    SearchTable {
        schema: "public".into(),
        table: name.into(),
    }
}

#[test]
fn search_event_matches_its_fixture() {
    check_fixture(
        "search-event",
        &[
            SearchEvent::Searching {
                table: table("customers"),
                index: 2,
                total: 14,
            },
            SearchEvent::Matched {
                table: table("customers"),
                rows: 3,
                more: false,
                filter: "\"email\" ILIKE '%ann%' ESCAPE '!'".into(),
            },
            SearchEvent::Skipped {
                table: table("events"),
                reason: SkipReason::TimedOut { seconds: 10 },
            },
            SearchEvent::Skipped {
                table: table("secrets"),
                reason: SkipReason::Failed {
                    error: DriverError::Query {
                        message: "permission denied for table secrets".into(),
                        code: Some("42501".into()),
                    },
                },
            },
        ],
    );
}

#[test]
fn search_summary_matches_its_fixture() {
    check_fixture(
        "search-summary",
        &[SearchSummary {
            searched: 14,
            matched: 2,
            stopped: false,
        }],
    );
}
