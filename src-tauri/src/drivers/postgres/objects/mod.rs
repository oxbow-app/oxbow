//! `SchemaObjectReader` for PostgreSQL: routines, sequences and enum types of a schema from `pg_catalog`,
//! read in parallel (tokio-postgres pipelines them on the one connection), and their scripts.

mod ddl;
mod sql;

use async_trait::async_trait;
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::domain::{
    DriverError, EnumTypeInfo, RoutineInfo, RoutineKind, SchemaObjectKind, SchemaObjectRef,
    SchemaObjects, SequenceInfo,
};
use crate::drivers::SchemaObjectReader;

use super::errors::{self, Phase};
use super::introspection::undefined_table;
use super::session::PostgresSession;
use ddl::SequenceParts;

const SQLSTATE_UNDEFINED_FUNCTION: &str = "42883";
const SQLSTATE_AMBIGUOUS_FUNCTION: &str = "42725";
const SQLSTATE_UNDEFINED_OBJECT: &str = "42704";

#[async_trait]
impl SchemaObjectReader for PostgresSession {
    async fn schema_objects(&self, schema: &str) -> Result<SchemaObjects, DriverError> {
        let by_schema: [&(dyn ToSql + Sync); 1] = [&schema];
        let (routines, sequences, enums) = futures_util::try_join!(
            self.client.query(sql::ROUTINES_SQL, &by_schema),
            self.client.query(sql::SEQUENCES_SQL, &by_schema),
            self.client.query(sql::ENUMS_SQL, &by_schema),
        )
        .map_err(to_driver_error)?;

        let mut routines = decode(&routines, routine_row).map_err(to_driver_error)?;
        routines.sort_by(|left, right| {
            (&left.name, &left.signature).cmp(&(&right.name, &right.signature))
        });
        let mut sequences =
            decode(&sequences, |row| sequence_row(row, schema)).map_err(to_driver_error)?;
        sequences.sort_by(|left, right| left.name.cmp(&right.name));
        let mut enums = decode(&enums, enum_row).map_err(to_driver_error)?;
        enums.sort_by(|left, right| left.name.cmp(&right.name));

        Ok(SchemaObjects {
            routines,
            sequences,
            enums,
            events: Vec::new(),
        })
    }

    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        match object.kind {
            SchemaObjectKind::Function => {
                self.routine_definition(schema, object, RoutineKind::Function)
                    .await
            }
            SchemaObjectKind::Procedure => {
                self.routine_definition(schema, object, RoutineKind::Procedure)
                    .await
            }
            SchemaObjectKind::Sequence => self.sequence_definition(schema, &object.name).await,
            SchemaObjectKind::Enum => self.enum_definition(schema, &object.name).await,
            SchemaObjectKind::Event => Err(DriverError::Query {
                message: "PostgreSQL has no scheduled events".into(),
                code: None,
            }),
            SchemaObjectKind::Trigger => self.trigger_definition(schema, object).await,
        }
    }
}

impl PostgresSession {
    async fn routine_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
        kind: RoutineKind,
    ) -> Result<String, DriverError> {
        let (prokinds, keyword): (&[&str], _) = match kind {
            RoutineKind::Function => (&["f", "w"], "FUNCTION"),
            RoutineKind::Procedure => (&["p"], "PROCEDURE"),
        };
        let rows = self
            .client
            .query(
                sql::ROUTINE_DEFINITION_SQL,
                &[&schema, &object.name, &prokinds, &object.signature],
            )
            .await
            .map_err(to_driver_error)?;
        let row = match rows.as_slice() {
            [row] => row,
            [] => {
                return Err(DriverError::Query {
                    message: format!(
                        "{} {schema}.{}({}) does not exist",
                        keyword.to_lowercase(),
                        object.name,
                        object.signature.as_deref().unwrap_or("...")
                    ),
                    code: Some(SQLSTATE_UNDEFINED_FUNCTION.to_owned()),
                });
            }
            _ => {
                return Err(DriverError::Query {
                    message: format!(
                        "{schema}.{} has several overloads; pass the signature of one",
                        object.name
                    ),
                    code: Some(SQLSTATE_AMBIGUOUS_FUNCTION.to_owned()),
                });
            }
        };
        let read = || -> Result<_, tokio_postgres::Error> {
            let definition: String = row.try_get(0)?;
            let comment: Option<String> = row.try_get(1)?;
            let target: String = row.try_get(2)?;
            Ok(ddl::routine_ddl(
                keyword,
                &definition,
                &target,
                comment.as_deref(),
            ))
        };
        read().map_err(to_driver_error)
    }

    async fn trigger_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        let table = object.table.as_deref().unwrap_or_default();
        let row = self
            .client
            .query_opt(
                sql::TRIGGER_DEFINITION_SQL,
                &[&schema, &table, &object.name],
            )
            .await
            .map_err(to_driver_error)?
            .ok_or_else(|| DriverError::Query {
                message: format!("trigger {} on {schema}.{table} does not exist", object.name),
                code: Some(SQLSTATE_UNDEFINED_OBJECT.to_owned()),
            })?;
        let definition: String = row.try_get(0).map_err(to_driver_error)?;
        Ok(format!("{};", definition.trim_end()))
    }

    async fn sequence_definition(&self, schema: &str, name: &str) -> Result<String, DriverError> {
        let row = self
            .client
            .query_opt(sql::SEQUENCE_DEFINITION_SQL, &[&schema, &name])
            .await
            .map_err(to_driver_error)?
            .ok_or_else(|| undefined_table(schema, name))?;
        let parts = sequence_parts(&row).map_err(to_driver_error)?;
        Ok(ddl::sequence_ddl(&parts))
    }

    async fn enum_definition(&self, schema: &str, name: &str) -> Result<String, DriverError> {
        let row = self
            .client
            .query_opt(sql::ENUM_DEFINITION_SQL, &[&schema, &name])
            .await
            .map_err(to_driver_error)?
            .ok_or_else(|| DriverError::Query {
                message: format!("type {schema}.{name} does not exist"),
                code: Some(SQLSTATE_UNDEFINED_OBJECT.to_owned()),
            })?;
        let read = || -> Result<_, tokio_postgres::Error> {
            let qualified_name: String = row.try_get(0)?;
            let labels: Vec<String> = row.try_get(1)?;
            let comment: Option<String> = row.try_get(2)?;
            Ok(ddl::enum_ddl(&qualified_name, &labels, comment.as_deref()))
        };
        read().map_err(to_driver_error)
    }
}

fn to_driver_error(error: tokio_postgres::Error) -> DriverError {
    errors::map_error(&error, Phase::Session)
}

fn decode<T>(
    rows: &[Row],
    read: impl Fn(&Row) -> Result<T, tokio_postgres::Error>,
) -> Result<Vec<T>, tokio_postgres::Error> {
    rows.iter().map(read).collect()
}

fn routine_row(row: &Row) -> Result<RoutineInfo, tokio_postgres::Error> {
    let prokind: String = row.try_get(1)?;
    Ok(RoutineInfo {
        name: row.try_get(0)?,
        kind: routine_kind(&prokind),
        arguments: row.try_get(2)?,
        signature: row.try_get(3)?,
        return_type: row.try_get(4)?,
        language: row.try_get(5)?,
    })
}

fn routine_kind(prokind: &str) -> RoutineKind {
    match prokind {
        "p" => RoutineKind::Procedure,
        _ => RoutineKind::Function,
    }
}

fn sequence_row(row: &Row, schema: &str) -> Result<SequenceInfo, tokio_postgres::Error> {
    let table_schema: Option<String> = row.try_get(4)?;
    let table: Option<String> = row.try_get(5)?;
    let column: Option<String> = row.try_get(6)?;
    Ok(SequenceInfo {
        name: row.try_get(0)?,
        data_type: row.try_get(1)?,
        increment: row.try_get(2)?,
        last_value: row.try_get(3)?,
        owned_by: owner_label(schema, table_schema, table, column),
    })
}

/// `table.column` when the table is in the sequence's schema, `schema.table.column` otherwise.
fn owner_label(
    schema: &str,
    table_schema: Option<String>,
    table: Option<String>,
    column: Option<String>,
) -> Option<String> {
    let (Some(table_schema), Some(table), Some(column)) = (table_schema, table, column) else {
        return None;
    };
    if table_schema == schema {
        return Some(format!("{table}.{column}"));
    }
    Some(format!("{table_schema}.{table}.{column}"))
}

fn enum_row(row: &Row) -> Result<EnumTypeInfo, tokio_postgres::Error> {
    Ok(EnumTypeInfo {
        name: row.try_get(0)?,
        labels: row.try_get(1)?,
    })
}

fn sequence_parts(row: &Row) -> Result<SequenceParts, tokio_postgres::Error> {
    Ok(SequenceParts {
        qualified_name: row.try_get(0)?,
        data_type: row.try_get(1)?,
        start: row.try_get(2)?,
        increment: row.try_get(3)?,
        min_value: row.try_get(4)?,
        max_value: row.try_get(5)?,
        cache: row.try_get(6)?,
        cycle: row.try_get(7)?,
        owned_by: row.try_get(8)?,
        comment: row.try_get(9)?,
    })
}

#[cfg(test)]
mod tests {
    use super::{owner_label, routine_kind};
    use crate::domain::RoutineKind;

    #[test]
    fn only_prokind_p_is_a_procedure() {
        assert_eq!(routine_kind("p"), RoutineKind::Procedure);
        assert_eq!(routine_kind("f"), RoutineKind::Function);
        assert_eq!(routine_kind("w"), RoutineKind::Function);
    }

    #[test]
    fn an_owner_in_the_same_schema_is_named_without_it() {
        assert_eq!(
            owner_label(
                "public",
                Some("public".into()),
                Some("orders".into()),
                Some("no".into())
            ),
            Some("orders.no".into())
        );
    }

    #[test]
    fn an_owner_in_another_schema_is_qualified() {
        assert_eq!(
            owner_label(
                "public",
                Some("sales".into()),
                Some("orders".into()),
                Some("no".into())
            ),
            Some("sales.orders.no".into())
        );
    }

    #[test]
    fn a_sequence_without_owner_has_no_label() {
        assert_eq!(owner_label("public", None, None, None), None);
    }
}
