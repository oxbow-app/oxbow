//! The objects of a schema other than tables and views (routines, sequences, enum types, scheduled events),
//! for the sidebar, and the reference the UI sends back to read one object's definition. Engine-neutral: a
//! list an engine does not have is empty (MySQL has no sequences or enum types, PostgreSQL no events).

use serde::{Deserialize, Serialize};

/// Everything in one schema besides its relations. Each list is sorted by name (byte order); overloaded
/// PostgreSQL routines are sorted by `signature` after the name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaObjects {
    pub routines: Vec<RoutineInfo>,
    pub sequences: Vec<SequenceInfo>,
    pub enums: Vec<EnumTypeInfo>,
    pub events: Vec<EventInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RoutineKind {
    Function,
    Procedure,
}

/// A function or procedure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutineInfo {
    pub name: String,
    pub kind: RoutineKind,
    /// The argument list as declared, for display: `a integer, b text DEFAULT 'x'::text`,
    /// `IN id int, OUT total decimal(10,2)`. Empty when there are none.
    pub arguments: String,
    /// What tells overloads apart: the input argument types (`integer, text`) in PostgreSQL, empty in MySQL
    /// (which has no overloading). Sent back unchanged in [`SchemaObjectRef::signature`].
    pub signature: String,
    /// `integer`, `SETOF record`, `TABLE(x integer)`; `None` for procedures.
    pub return_type: Option<String>,
    /// `plpgsql`, `sql`, `c`, ... in PostgreSQL; `SQL` in MySQL.
    pub language: String,
}

/// A PostgreSQL sequence. Identity columns' sequences are left out (they belong to their column); a
/// `serial` column's sequence is listed, with `owned_by` set. The numbers are strings because a `bigint`
/// does not fit a JavaScript number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SequenceInfo {
    pub name: String,
    /// `smallint`, `integer` or `bigint`.
    pub data_type: String,
    pub increment: String,
    /// The last value handed out; `None` before the first `nextval` or without privilege on the sequence.
    pub last_value: Option<String>,
    /// `table.column` (in the same schema) or `schema.table.column` for `OWNED BY`.
    pub owned_by: Option<String>,
}

/// A PostgreSQL enum type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumTypeInfo {
    pub name: String,
    /// In declaration order.
    pub labels: Vec<String>,
}

/// A MySQL scheduled event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventInfo {
    pub name: String,
    /// `EVERY 1 DAY` or `AT 2026-01-01 00:00:00`.
    pub schedule: String,
    pub enabled: bool,
}

/// Which kind of object a [`SchemaObjectRef`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SchemaObjectKind {
    Function,
    Procedure,
    Sequence,
    Enum,
    Event,
    /// A trigger of a table; its [`SchemaObjectRef::table`] names the table.
    Trigger,
}

impl From<RoutineKind> for SchemaObjectKind {
    fn from(kind: RoutineKind) -> Self {
        match kind {
            RoutineKind::Function => Self::Function,
            RoutineKind::Procedure => Self::Procedure,
        }
    }
}

/// One object of a schema, as the UI asks for its definition.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaObjectRef {
    pub kind: SchemaObjectKind,
    pub name: String,
    /// A routine's [`RoutineInfo::signature`], to pick one overload. Without it, a PostgreSQL name with
    /// several overloads is an error. Ignored for other kinds and in MySQL.
    #[serde(default)]
    pub signature: Option<String>,
    /// The table of a trigger: PostgreSQL trigger names are only unique per table. Ignored for other kinds.
    #[serde(default)]
    pub table: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_ref_reads_camel_case_with_an_optional_signature() {
        let routine: SchemaObjectRef =
            serde_json::from_str(r#"{"kind":"function","name":"add","signature":"integer, text"}"#)
                .unwrap();
        let sequence: SchemaObjectRef =
            serde_json::from_str(r#"{"kind":"sequence","name":"order_no"}"#).unwrap();

        assert_eq!(routine.signature.as_deref(), Some("integer, text"));
        assert_eq!(sequence.kind, SchemaObjectKind::Sequence);
        assert_eq!(sequence.signature, None);
    }

    #[test]
    fn schema_objects_serialize_in_camel_case() {
        let objects = SchemaObjects {
            routines: vec![RoutineInfo {
                name: "add".into(),
                kind: RoutineKind::Procedure,
                arguments: String::new(),
                signature: String::new(),
                return_type: None,
                language: "sql".into(),
            }],
            sequences: vec![SequenceInfo {
                name: "s".into(),
                data_type: "bigint".into(),
                increment: "1".into(),
                last_value: None,
                owned_by: None,
            }],
            ..SchemaObjects::default()
        };

        let json = serde_json::to_value(&objects).unwrap();

        assert_eq!(json["routines"][0]["kind"], "procedure");
        assert_eq!(json["routines"][0]["returnType"], serde_json::Value::Null);
        assert_eq!(json["sequences"][0]["dataType"], "bigint");
        assert_eq!(json["sequences"][0]["lastValue"], serde_json::Value::Null);
        assert_eq!(json["events"], serde_json::json!([]));
    }
}
