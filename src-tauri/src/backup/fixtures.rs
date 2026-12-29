//! Wire fixtures of the backup commands (see `commands::fixtures`): a sample of every type they send, as
//! Rust serializes it, for the TypeScript types to be checked against.

use std::path::PathBuf;

use crate::commands::check_fixture;
use crate::domain::{DriverError, NotExported};

use super::commands::{BackupSummary, RestoreSummary};
use super::{BackupError, BackupProgress, BackupRecord, RestoreProgress};

#[test]
fn backup_progress_matches_its_fixture() {
    check_fixture(
        "backup-progress",
        &[BackupProgress {
            table: "public.orders".into(),
            tables_done: 2,
            table_count: 9,
            rows: 120_000,
        }],
    );
}

#[test]
fn backup_summary_matches_its_fixture() {
    check_fixture(
        "backup-summary",
        &[BackupSummary {
            path: PathBuf::from(
                "/Users/me/Documents/Oxbow Backups/Shop/2026-11-10 14.32.05.sql.gz",
            ),
            size_bytes: 1_048_576,
            database: "shop".into(),
            tables: 9,
            rows: 250_000,
            not_exported: vec![NotExported::new(
                "policy",
                "public.orders.own_orders",
                "row-level security is not exported",
            )],
        }],
    );
}

#[test]
fn backup_record_matches_its_fixture() {
    let record = |schema: Option<&str>| BackupRecord {
        connection_id: "c1".into(),
        path: PathBuf::from("/Users/me/Documents/Oxbow Backups/Shop/2026-11-10 14.32.05.sql.gz"),
        database: "shop".into(),
        schema: schema.map(Into::into),
        created_at_ms: 1_794_321_125_000,
        size_bytes: 1_048_576,
    };
    check_fixture("backup-record", &[record(None), record(Some("public"))]);
}

#[test]
fn restore_progress_matches_its_fixture() {
    check_fixture(
        "restore-progress",
        &[RestoreProgress {
            bytes_read: 524_288,
            bytes_total: 1_048_576,
            statements: 340,
        }],
    );
}

#[test]
fn restore_summary_matches_its_fixture() {
    check_fixture(
        "restore-summary",
        &[RestoreSummary {
            database: "shop_copy".into(),
            statements: 680,
        }],
    );
}

#[test]
fn backup_error_matches_its_fixture() {
    check_fixture(
        "backup-error",
        &[
            BackupError::BackupWriteFailed {
                message: "No space left on device".into(),
            },
            BackupError::BackupStopped,
            BackupError::BackupUnreadableRows {
                table: "public.orders".into(),
            },
            BackupError::BackupListFailed {
                message: "Permission denied".into(),
            },
            BackupError::RestoreFileUnreadable {
                message: "No such file or directory".into(),
            },
            BackupError::RestoreFileNotText,
            BackupError::RestoreIntoReadOnly,
            BackupError::RestoreIntoNotEmpty {
                database: "shop".into(),
                relations: 12,
            },
            BackupError::RestoreNotConfirmed {
                database: "shop".into(),
            },
            BackupError::RestoreFailed {
                statement: 41,
                excerpt: "CREATE TABLE `orders`".into(),
                error: DriverError::Query {
                    message: "Table 'orders' already exists".into(),
                    code: Some("1050".into()),
                },
                rolled_back: false,
                applied: vec![
                    "CREATE TABLE `customers`".into(),
                    "INSERT INTO `customers` (3 statements)".into(),
                ],
            },
            BackupError::RestoreStopped {
                rolled_back: true,
                applied: Vec::new(),
            },
        ],
    );
}
