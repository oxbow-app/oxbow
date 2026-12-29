//! The rows of the administration catalog reads turned into sessions, users and grants. Every engine's SQL
//! returns the same columns (see `AdminDialect`), so this part is shared.

use crate::domain::Row;

use super::rows::{flag, int, text, text_list};
use super::types::{GrantScope, ServerProcess, ServerUser, UserGrant};

pub(super) fn process(row: &Row) -> Option<ServerProcess> {
    Some(ServerProcess {
        id: int(row, 0)?,
        user: text(row, 1),
        database: text(row, 2),
        client: text(row, 3),
        application: text(row, 4),
        state: text(row, 5),
        seconds: int(row, 6),
        query: text(row, 7),
    })
}

pub(super) fn user(row: &Row) -> Option<ServerUser> {
    let attributes = [
        (3, "Superuser"),
        (4, "Create Databases"),
        (5, "Create Roles"),
    ]
    .into_iter()
    .filter(|(index, _)| flag(row, *index) == Some(true))
    .map(|(_, label)| label.to_owned())
    .collect();
    Some(ServerUser {
        name: text(row, 0)?,
        host: text(row, 1),
        can_login: flag(row, 2),
        attributes,
        member_of: text_list(row, 6),
    })
}

/// The grant rows (one privilege each) gathered by scope, sorted by scope kind and then by name, with each
/// scope's privileges in the order the server listed them. Rows with an unknown scope are skipped.
pub(super) fn grants(rows: &[Row]) -> Vec<UserGrant> {
    let mut grants: Vec<UserGrant> = Vec::new();
    for row in rows {
        let (Some(scope), Some(privilege)) = (scope(row), text(row, 5)) else {
            continue;
        };
        match grants.iter_mut().find(|grant| grant.scope == scope) {
            Some(grant) if !grant.privileges.contains(&privilege) => {
                grant.privileges.push(privilege);
            }
            Some(_) => {}
            None => grants.push(UserGrant {
                scope,
                privileges: vec![privilege],
            }),
        }
    }
    grants.sort_by(|a, b| a.scope.cmp(&b.scope));
    grants
}

fn scope(row: &Row) -> Option<GrantScope> {
    let scope = match text(row, 0)?.as_str() {
        "global" => GrantScope::Global,
        "database" => GrantScope::Database {
            database: text(row, 1)?,
        },
        "schema" => GrantScope::Schema {
            schema: text(row, 2)?,
        },
        "table" => GrantScope::Table {
            schema: text(row, 2)?,
            table: text(row, 3)?,
        },
        "defaultTables" => GrantScope::DefaultTables {
            schema: text(row, 2),
            owner: text(row, 4)?,
        },
        _ => return None,
    };
    Some(scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Cell;

    fn grant_row(scope: &str, names: [Option<&str>; 4], privilege: &str) -> Row {
        let mut row = vec![Cell::Text(scope.into())];
        row.extend(
            names
                .iter()
                .map(|name| name.map_or(Cell::Null, |name| Cell::Text(name.into()))),
        );
        row.push(Cell::Text(privilege.into()));
        row
    }

    #[test]
    fn privileges_on_one_scope_are_gathered() {
        let rows = vec![
            grant_row(
                "table",
                [None, Some("public"), Some("orders"), None],
                "SELECT",
            ),
            grant_row("database", [Some("shop"), None, None, None], "CONNECT"),
            grant_row(
                "table",
                [None, Some("public"), Some("orders"), None],
                "INSERT",
            ),
        ];

        let grants = grants(&rows);

        assert_eq!(
            grants,
            [
                UserGrant {
                    scope: GrantScope::Database {
                        database: "shop".into()
                    },
                    privileges: vec!["CONNECT".into()],
                },
                UserGrant {
                    scope: GrantScope::Table {
                        schema: "public".into(),
                        table: "orders".into()
                    },
                    privileges: vec!["SELECT".into(), "INSERT".into()],
                },
            ]
        );
    }

    #[test]
    fn default_privileges_without_a_schema_apply_everywhere() {
        let rows = vec![grant_row(
            "defaultTables",
            [None, None, None, Some("app")],
            "SELECT",
        )];

        assert_eq!(
            grants(&rows)[0].scope,
            GrantScope::DefaultTables {
                schema: None,
                owner: "app".into()
            }
        );
    }

    #[test]
    fn a_user_row_lists_only_the_attributes_it_has() {
        let row = vec![
            Cell::Text("app".into()),
            Cell::Null,
            Cell::Bool(true),
            Cell::Bool(false),
            Cell::Bool(true),
            Cell::Null,
            Cell::Array(vec![Cell::Text("readers".into())]),
        ];

        let user = user(&row).unwrap();

        assert_eq!(user.attributes, ["Create Databases"]);
        assert_eq!(user.member_of, ["readers"]);
        assert_eq!(user.can_login, Some(true));
    }
}
