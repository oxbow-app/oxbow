//! What the session's login may do, from `SHOW GRANTS`.
//!
//! `SHOW GRANTS` over `information_schema`: it works for every user on every version, and it lists the roles
//! granted to the login, which the `information_schema` privilege tables leave out without a trace.

use async_trait::async_trait;
use mysql_async::prelude::Queryable;

use crate::domain::{DriverError, LoginPrivileges};
use crate::drivers::LoginInspector;

use super::introspection::session_error;
use super::session::MySqlSession;

const WRITES_ROWS: [&str; 3] = ["INSERT", "UPDATE", "DELETE"];
const CHANGES_TABLES: [&str; 2] = ["DROP", "ALTER"];

#[async_trait]
impl LoginInspector for MySqlSession {
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError> {
        let mut conn = self.conn.lock().await;
        let current: Option<String> = conn
            .query_first("SELECT CURRENT_USER()")
            .await
            .map_err(session_error)?;
        let grants: Vec<String> = conn.query("SHOW GRANTS").await.map_err(session_error)?;
        let user = current
            .as_deref()
            .and_then(|current| current.rsplit_once('@'))
            .map_or_else(
                || current.clone().unwrap_or_default(),
                |(user, _)| user.to_owned(),
            );
        Ok(Some(privileges(user, &grants)))
    }
}

/// What `grants` (the lines of `SHOW GRANTS`) allow. A role granted to the login hides what the role allows,
/// so a privilege not found on the login's own lines is unknown rather than missing.
fn privileges(user: String, grants: &[String]) -> LoginPrivileges {
    let mut writes_rows = false;
    let mut changes_tables = false;
    let mut through_roles = false;
    for grant in grants {
        let Some(privileges) = granted_privileges(grant) else {
            through_roles = true;
            continue;
        };
        let has = |wanted: &[&str]| {
            privileges.iter().any(|privilege| {
                matches!(privilege.as_str(), "ALL" | "ALL PRIVILEGES")
                    || wanted.contains(&privilege.as_str())
            })
        };
        writes_rows |= has(&WRITES_ROWS);
        changes_tables |= has(&CHANGES_TABLES);
    }
    let known = |found: bool| (found || !through_roles).then_some(found);
    LoginPrivileges {
        user,
        writes_rows: known(writes_rows),
        changes_tables: known(changes_tables),
    }
}

/// The privileges a `GRANT <privileges> ON <target> TO ...` line gives on tables, upper case and without column
/// lists. `None` for a line that grants a role (it has no `ON`). Routines and proxy users are not tables, so their
/// lines give nothing here.
fn granted_privileges(grant: &str) -> Option<Vec<String>> {
    let rest = grant.strip_prefix("GRANT ")?;
    let (privileges, target) = split_outside_quotes(rest, " ON ")?;
    let target = target.trim_start();
    if ["PROCEDURE ", "FUNCTION "]
        .iter()
        .any(|routine| target.starts_with(routine))
    {
        return Some(Vec::new());
    }
    Some(
        split_list(privileges)
            .into_iter()
            .map(|privilege| {
                let name = privilege.split('(').next().unwrap_or_default();
                name.trim().to_ascii_uppercase()
            })
            .filter(|privilege| privilege != "PROXY")
            .collect(),
    )
}

/// `text` split at the first `separator` outside backticks, quotes and parentheses.
fn split_outside_quotes<'a>(text: &'a str, separator: &str) -> Option<(&'a str, &'a str)> {
    let mut quote = None;
    let mut depth = 0_u32;
    for (index, char) in text.char_indices() {
        match (quote, char) {
            (Some(open), _) if char == open => quote = None,
            (Some(_), _) => {}
            (None, '`' | '\'' | '"') => quote = Some(char),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, _) if depth == 0 && text[index..].starts_with(separator) => {
                return Some((&text[..index], &text[index + separator.len()..]));
            }
            _ => {}
        }
    }
    None
}

/// The items of a comma-separated privilege list, keeping the commas inside a column list.
fn split_list(list: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut rest = list;
    while let Some((item, after)) = split_outside_quotes(rest, ",") {
        items.push(item);
        rest = after;
    }
    items.push(rest);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(grants: &[&str]) -> (Option<bool>, Option<bool>) {
        let grants: Vec<String> = grants.iter().map(|grant| (*grant).to_owned()).collect();
        let privileges = privileges("u".to_owned(), &grants);
        (privileges.writes_rows, privileges.changes_tables)
    }

    #[test]
    fn select_only_grants_neither_write_nor_change_tables() {
        assert_eq!(
            check(&[
                "GRANT USAGE ON *.* TO `reader`@`%`",
                "GRANT SELECT, SHOW VIEW ON `shop`.* TO `reader`@`%`",
            ]),
            (Some(false), Some(false))
        );
    }

    #[test]
    fn all_privileges_on_a_database_writes_and_changes_tables() {
        assert_eq!(
            check(&["GRANT ALL PRIVILEGES ON `oxbow`.* TO `oxbow`@`%`"]),
            (Some(true), Some(true))
        );
    }

    #[test]
    fn a_column_list_does_not_hide_the_privilege_or_split_the_list() {
        assert_eq!(
            check(&["GRANT SELECT, UPDATE (`a`, `b`) ON `shop`.`orders` TO `u`@`%`"]),
            (Some(true), Some(false))
        );
    }

    #[test]
    fn dynamic_privileges_without_spaces_are_read_one_by_one() {
        assert_eq!(
            check(&["GRANT APPLICATION_PASSWORD_ADMIN,DROP,SELECT ON *.* TO `root`@`localhost`"]),
            (Some(false), Some(true))
        );
    }

    #[test]
    fn a_granted_role_makes_what_is_not_found_unknown() {
        assert_eq!(
            check(&[
                "GRANT USAGE ON *.* TO `u`@`%`",
                "GRANT INSERT ON `shop`.* TO `u`@`%`",
                "GRANT `app_admin`@`%` TO `u`@`%`",
            ]),
            (Some(true), None)
        );
    }

    #[test]
    fn routine_and_proxy_grants_give_nothing_on_tables() {
        assert_eq!(
            check(&[
                "GRANT EXECUTE, ALTER ROUTINE ON PROCEDURE `shop`.`purge` TO `u`@`%`",
                "GRANT PROXY ON ``@`` TO `u`@`%` WITH GRANT OPTION",
            ]),
            (Some(false), Some(false))
        );
    }

    #[test]
    fn a_quoted_name_with_on_inside_is_not_the_target() {
        assert_eq!(
            check(&["GRANT SELECT ON ` ON `.* TO `u`@`%`"]),
            (Some(false), Some(false))
        );
    }
}
