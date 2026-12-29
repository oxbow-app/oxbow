//! `SchemaObjectReader` for MySQL: stored functions, procedures and events of a database from
//! `information_schema` (which only shows what the user has some privilege on), and their
//! `SHOW CREATE FUNCTION|PROCEDURE|EVENT|TRIGGER`. MySQL has no sequences or enum types (`ENUM` is a column type).

use std::collections::HashMap;

use async_trait::async_trait;
use mysql_async::Row;
use mysql_async::prelude::Queryable;

use crate::domain::{
    DriverError, EventInfo, RoutineInfo, RoutineKind, SchemaObjectKind, SchemaObjectRef,
    SchemaObjects,
};
use crate::drivers::SchemaObjectReader;

use super::introspection::{session_error, take};
use super::session::MySqlSession;
use super::structure::quote_identifier;

const ROUTINES_SQL: &str = r"
SELECT ROUTINE_NAME, ROUTINE_TYPE, DTD_IDENTIFIER, ROUTINE_BODY
FROM information_schema.ROUTINES
WHERE ROUTINE_SCHEMA = ?
";

/// Every argument of the database's routines, in order. Position 0 is a function's return value.
const PARAMETERS_SQL: &str = r"
SELECT SPECIFIC_NAME, ROUTINE_TYPE, PARAMETER_MODE, PARAMETER_NAME, DTD_IDENTIFIER
FROM information_schema.PARAMETERS
WHERE SPECIFIC_SCHEMA = ? AND ORDINAL_POSITION > 0
ORDER BY SPECIFIC_NAME, ROUTINE_TYPE, ORDINAL_POSITION
";

/// `EXECUTE_AT` as text: the binary protocol would send a date value.
const EVENTS_SQL: &str = r"
SELECT EVENT_NAME, EVENT_TYPE, CAST(EXECUTE_AT AS CHAR), INTERVAL_VALUE, INTERVAL_FIELD, STATUS
FROM information_schema.EVENTS
WHERE EVENT_SCHEMA = ?
";

/// One row of `PARAMETERS_SQL`.
struct ParameterRow {
    routine: String,
    routine_type: String,
    mode: Option<String>,
    name: Option<String>,
    data_type: String,
}

/// One row of `EVENTS_SQL`.
struct EventRow {
    name: String,
    event_type: String,
    execute_at: Option<String>,
    interval_value: Option<String>,
    interval_field: Option<String>,
    status: String,
}

#[async_trait]
impl SchemaObjectReader for MySqlSession {
    async fn schema_objects(&self, schema: &str) -> Result<SchemaObjects, DriverError> {
        let mut conn = self.conn.lock().await;
        let routines: Vec<Row> = conn
            .exec(ROUTINES_SQL, (schema,))
            .await
            .map_err(session_error)?;
        let parameters: Vec<Row> = conn
            .exec(PARAMETERS_SQL, (schema,))
            .await
            .map_err(session_error)?;
        let events: Vec<Row> = conn
            .exec(EVENTS_SQL, (schema,))
            .await
            .map_err(session_error)?;
        drop(conn);

        let parameters = read_rows(parameters, |row| {
            Ok(ParameterRow {
                routine: take(row, 0)?,
                routine_type: take(row, 1)?,
                mode: take(row, 2)?,
                name: take(row, 3)?,
                data_type: take(row, 4)?,
            })
        })?;
        let mut arguments = group_arguments(parameters);
        let mut routines = read_rows(routines, |row| {
            let key: (String, String) = (take(row, 0)?, take(row, 1)?);
            let return_type: Option<String> = take(row, 2)?;
            let language: String = take(row, 3)?;
            let arguments = arguments.remove(&key).unwrap_or_default();
            let (name, routine_type) = key;
            Ok(RoutineInfo {
                kind: routine_kind(&routine_type),
                arguments,
                signature: String::new(),
                return_type,
                language,
                name,
            })
        })?;
        routines.sort_by(|left, right| left.name.cmp(&right.name));
        let mut events = read_rows(events, |row| {
            let event = EventRow {
                name: take(row, 0)?,
                event_type: take(row, 1)?,
                execute_at: take(row, 2)?,
                interval_value: take(row, 3)?,
                interval_field: take(row, 4)?,
                status: take(row, 5)?,
            };
            Ok(EventInfo {
                schedule: schedule(&event),
                enabled: event.status == "ENABLED",
                name: event.name,
            })
        })?;
        events.sort_by(|left, right| left.name.cmp(&right.name));

        Ok(SchemaObjects {
            routines,
            events,
            ..SchemaObjects::default()
        })
    }

    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        let Some((keyword, column)) = show_create(object.kind) else {
            return Err(DriverError::Query {
                message: format!("MySQL has no {}", kind_plural(object.kind)),
                code: None,
            });
        };
        let sql = format!(
            "SHOW CREATE {keyword} {}.{}",
            quote_identifier(schema),
            quote_identifier(&object.name)
        );
        let row: Option<Row> = self
            .conn
            .lock()
            .await
            .query_first(sql)
            .await
            .map_err(session_error)?;
        // A missing routine or event is a server error (1305, 1539), so no row only means a broken server.
        let Some(mut row) = row else {
            return Err(DriverError::Query {
                message: format!("{schema}.{} does not exist", object.name),
                code: None,
            });
        };
        let definition: Option<String> = take(&mut row, column)?;
        let Some(definition) = definition else {
            return Err(DriverError::Query {
                message: format!(
                    "the definition of {schema}.{} is hidden: only its definer or a user with \
                     SHOW_ROUTINE can read it",
                    object.name
                ),
                code: None,
            });
        };
        Ok(script(&definition))
    }
}

/// The `SHOW CREATE` statement ending in `;`. A body with `;` inside (`BEGIN ... END`) is wrapped in
/// `DELIMITER ;;`, as `mysqldump` does, so the script still splits into one statement.
fn script(definition: &str) -> String {
    let definition = definition.trim_end().trim_end_matches(';');
    if definition.contains(';') {
        return format!("DELIMITER ;;\n{definition};;\nDELIMITER ;");
    }
    format!("{definition};")
}

fn read_rows<T>(
    rows: Vec<Row>,
    mut read: impl FnMut(&mut Row) -> Result<T, DriverError>,
) -> Result<Vec<T>, DriverError> {
    rows.into_iter().map(|mut row| read(&mut row)).collect()
}

fn routine_kind(routine_type: &str) -> RoutineKind {
    match routine_type {
        "PROCEDURE" => RoutineKind::Procedure,
        _ => RoutineKind::Function,
    }
}

/// The argument list of each routine, keyed by name and type (a function and a procedure may share a
/// name). Procedure arguments carry their mode (`IN`, `OUT`, `INOUT`); function arguments are always `IN`,
/// which MySQL does not let you write. Rows arrive in argument order.
fn group_arguments(rows: Vec<ParameterRow>) -> HashMap<(String, String), String> {
    let mut lists: HashMap<(String, String), Vec<String>> = HashMap::new();
    for row in rows {
        let name = row.name.unwrap_or_default();
        let argument = match (row.routine_type.as_str(), row.mode) {
            ("PROCEDURE", Some(mode)) => format!("{mode} {name} {}", row.data_type),
            _ => format!("{name} {}", row.data_type),
        };
        lists
            .entry((row.routine, row.routine_type))
            .or_default()
            .push(argument);
    }
    lists
        .into_iter()
        .map(|(key, arguments)| (key, arguments.join(", ")))
        .collect()
}

/// `EVERY 1 DAY`, `EVERY '1:30' HOUR_MINUTE` (`INTERVAL_VALUE` holds a compound interval already quoted)
/// or `AT 2026-01-01 00:00:00`.
fn schedule(event: &EventRow) -> String {
    if event.event_type != "RECURRING" {
        return format!("AT {}", event.execute_at.as_deref().unwrap_or("?"));
    }
    let value = event.interval_value.as_deref().unwrap_or("?");
    let field = event.interval_field.as_deref().unwrap_or("?");
    format!("EVERY {value} {field}")
}

/// The `SHOW CREATE` keyword for `kind` and the result column holding the statement.
fn show_create(kind: SchemaObjectKind) -> Option<(&'static str, usize)> {
    match kind {
        SchemaObjectKind::Function => Some(("FUNCTION", 2)),
        SchemaObjectKind::Procedure => Some(("PROCEDURE", 2)),
        SchemaObjectKind::Event => Some(("EVENT", 3)),
        SchemaObjectKind::Trigger => Some(("TRIGGER", 2)),
        SchemaObjectKind::Sequence | SchemaObjectKind::Enum => None,
    }
}

fn kind_plural(kind: SchemaObjectKind) -> &'static str {
    match kind {
        SchemaObjectKind::Function => "functions",
        SchemaObjectKind::Procedure => "procedures",
        SchemaObjectKind::Sequence => "sequences",
        SchemaObjectKind::Enum => "enum types",
        SchemaObjectKind::Event => "events",
        SchemaObjectKind::Trigger => "triggers",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parameter(
        routine: &str,
        routine_type: &str,
        mode: &str,
        name: &str,
        ty: &str,
    ) -> ParameterRow {
        ParameterRow {
            routine: routine.into(),
            routine_type: routine_type.into(),
            mode: Some(mode.into()),
            name: Some(name.into()),
            data_type: ty.into(),
        }
    }

    fn event(event_type: &str, value: Option<&str>, field: Option<&str>) -> EventRow {
        EventRow {
            name: "e".into(),
            event_type: event_type.into(),
            execute_at: Some("2026-01-01 00:00:00".into()),
            interval_value: value.map(Into::into),
            interval_field: field.map(Into::into),
            status: "ENABLED".into(),
        }
    }

    #[test]
    fn procedure_arguments_keep_their_mode_and_function_arguments_do_not() {
        let arguments = group_arguments(vec![
            parameter("total", "PROCEDURE", "IN", "id", "int"),
            parameter("total", "PROCEDURE", "OUT", "amount", "decimal(10,2)"),
            parameter("total", "FUNCTION", "IN", "id", "int"),
        ]);

        assert_eq!(
            arguments[&("total".to_owned(), "PROCEDURE".to_owned())],
            "IN id int, OUT amount decimal(10,2)"
        );
        assert_eq!(
            arguments[&("total".to_owned(), "FUNCTION".to_owned())],
            "id int"
        );
    }

    #[test]
    fn a_recurring_event_shows_its_interval() {
        assert_eq!(
            schedule(&event("RECURRING", Some("1"), Some("DAY"))),
            "EVERY 1 DAY"
        );
        assert_eq!(
            schedule(&event("RECURRING", Some("'1:30'"), Some("HOUR_MINUTE"))),
            "EVERY '1:30' HOUR_MINUTE"
        );
    }

    #[test]
    fn a_one_time_event_shows_when_it_runs() {
        assert_eq!(
            schedule(&event("ONE TIME", None, None)),
            "AT 2026-01-01 00:00:00"
        );
    }

    #[test]
    fn sequences_and_enums_have_no_show_create() {
        assert_eq!(show_create(SchemaObjectKind::Sequence), None);
        assert_eq!(show_create(SchemaObjectKind::Enum), None);
        assert_eq!(show_create(SchemaObjectKind::Event), Some(("EVENT", 3)));
    }

    #[test]
    fn a_single_statement_body_ends_in_a_semicolon() {
        assert_eq!(
            script("CREATE FUNCTION `f`() RETURNS int\n    DETERMINISTIC\nRETURN 1\n"),
            "CREATE FUNCTION `f`() RETURNS int\n    DETERMINISTIC\nRETURN 1;"
        );
    }

    #[test]
    fn a_compound_body_is_wrapped_in_a_delimiter() {
        assert_eq!(
            script("CREATE PROCEDURE `p`()\nBEGIN\n  SET @a = 1;\nEND"),
            "DELIMITER ;;\nCREATE PROCEDURE `p`()\nBEGIN\n  SET @a = 1;\nEND;;\nDELIMITER ;"
        );
    }

    #[test]
    fn only_procedure_is_a_procedure() {
        assert_eq!(routine_kind("PROCEDURE"), RoutineKind::Procedure);
        assert_eq!(routine_kind("FUNCTION"), RoutineKind::Function);
    }
}
