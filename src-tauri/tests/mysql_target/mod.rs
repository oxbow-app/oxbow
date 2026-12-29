//! Which server the `mysql_*` integration tests talk to. They run against MySQL by default; with
//! `OXBOW_MYSQL_TARGET=mariadb` they run, unchanged, against the `mariadb` compose service (port 33079):
//!
//! `OXBOW_MYSQL_TARGET=mariadb cargo test --all-features --test mysql_contract -- --ignored`

#![allow(dead_code)]

use oxbow_lib::domain::EngineKind;
use oxbow_lib::drivers::mysql::MySqlConnector;

const TARGET_VARIABLE: &str = "OXBOW_MYSQL_TARGET";

/// Whether the run targets MariaDB.
pub fn is_mariadb() -> bool {
    std::env::var(TARGET_VARIABLE).is_ok_and(|target| target.eq_ignore_ascii_case("mariadb"))
}

/// The engine a saved connection to the target would have.
pub fn engine() -> EngineKind {
    if is_mariadb() {
        return EngineKind::MariaDb;
    }
    EngineKind::MySql
}

/// The host port of the target's compose service.
pub fn port() -> u16 {
    if is_mariadb() {
        return 33079;
    }
    33069
}

/// The connector registered for the target's engine.
pub fn connector() -> MySqlConnector {
    if is_mariadb() {
        return MySqlConnector::mariadb();
    }
    MySqlConnector::new()
}

/// `expected` on MySQL, `mariadb` on MariaDB: for the few values the two servers spell differently.
pub fn pick<T>(expected: T, mariadb: T) -> T {
    if is_mariadb() {
        return mariadb;
    }
    expected
}

/// Declared types as MySQL 8 spells them, in a type or any text holding types (a routine signature).
/// MariaDB still prints the display width of integer types (`int(11)`, `bigint(20) unsigned`), which MySQL 8
/// dropped except for `tinyint(1)`; the width changes nothing about the values, so the tests compare
/// without it. On MySQL the text is returned unchanged.
pub fn declared(text: &str) -> String {
    if !is_mariadb() {
        return text.to_owned();
    }
    let mut kept = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("int(") {
        let (head, tail) = rest.split_at(at + "int".len());
        kept.push_str(head);
        let before = &head[..head.len() - "int".len()];
        let is_integer_type = ["", "tiny", "small", "medium", "big"].iter().any(|prefix| {
            before.strip_suffix(prefix).is_some_and(|start| {
                !start.ends_with(|character: char| character.is_ascii_alphanumeric())
            })
        });
        let width = tail[1..].split_once(')').filter(|(digits, _)| {
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        });
        rest = match width {
            Some((digits, after))
                if is_integer_type && !(before.ends_with("tiny") && digits == "1") =>
            {
                after
            }
            _ => tail,
        };
    }
    kept.push_str(rest);
    kept
}
