//! `schema_diagram` for PostgreSQL: the relations of a schema, then their columns, primary and foreign keys
//! and indexes, each in one query for the whole schema. The queries return the same columns as the
//! per-relation ones in `sql.rs`, plus the owning relation's oid last, so the same row readers decode them.

use std::collections::HashMap;

use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::domain::{DiagramTable, DriverError, ForeignKey, SchemaDiagram};

use super::super::errors::{self, Phase};
use super::super::session::PostgresSession;
use super::rows::{ColumnRow, ConstraintRow, IndexRow};
use super::{
    column_row, constraint_row, decode, foreign_key, index_row, primary_key_of, rows,
    structure_columns, table_indexes,
};

/// The schema's tables and views, as the sidebar lists them (partitions are left out, their parent stands
/// for them).
const RELATIONS_SQL: &str = r"
SELECT c.oid, c.relname::text, c.relkind::text, pg_catalog.obj_description(c.oid, 'pg_class')
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f', 'v', 'm') AND NOT c.relispartition
";

/// `sql::COLUMNS_SQL` for every relation of the schema, with the relation's oid last.
const COLUMNS_SQL: &str = r"
SELECT a.attname::text, pg_catalog.quote_ident(a.attname),
       pg_catalog.format_type(a.atttypid, a.atttypmod), NOT a.attnotnull,
       a.attidentity::text, a.attgenerated::text,
       pg_catalog.pg_get_expr(d.adbin, d.adrelid, true),
       pg_catalog.col_description(a.attrelid, a.attnum),
       CASE WHEN a.attcollation <> t.typcollation AND co.collname IS NOT NULL
            THEN pg_catalog.quote_ident(co.collname) END,
       a.attrelid
FROM pg_catalog.pg_attribute a
JOIN pg_catalog.pg_class c ON c.oid = a.attrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
LEFT JOIN pg_catalog.pg_collation co ON co.oid = a.attcollation
WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f', 'v', 'm') AND NOT c.relispartition
  AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attrelid, a.attnum
";

/// `sql::CONSTRAINTS_SQL` (primary and foreign keys only) for the schema, with the relation's oid last.
const CONSTRAINTS_SQL: &str = r"
SELECT con.conname::text, pg_catalog.quote_ident(con.conname), con.contype::text,
       pg_catalog.pg_get_constraintdef(con.oid, true),
       pg_catalog.pg_get_expr(con.conbin, con.conrelid, true),
       ARRAY(SELECT a.attname::text
             FROM unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord)
             JOIN pg_catalog.pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum
             ORDER BY k.ord),
       fn.nspname::text, fc.relname::text,
       ARRAY(SELECT a.attname::text
             FROM unnest(con.confkey) WITH ORDINALITY AS k(attnum, ord)
             JOIN pg_catalog.pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.attnum
             ORDER BY k.ord),
       con.confupdtype::text, con.confdeltype::text,
       con.conrelid
FROM pg_catalog.pg_constraint con
JOIN pg_catalog.pg_class c ON c.oid = con.conrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN pg_catalog.pg_class fc ON fc.oid = con.confrelid
LEFT JOIN pg_catalog.pg_namespace fn ON fn.oid = fc.relnamespace
WHERE n.nspname = $1 AND NOT c.relispartition AND con.contype IN ('p', 'f')
";

/// `sql::INDEXES_SQL` for the schema, with the indexed relation's oid last.
const INDEXES_SQL: &str = r"
SELECT i.relname::text, am.amname::text, x.indisunique, x.indisprimary,
       ARRAY(SELECT pg_catalog.pg_get_indexdef(x.indexrelid, k, true)
                    || CASE
                         WHEN x.indoption[k - 1] & 3 = 3 THEN ' DESC'
                         WHEN x.indoption[k - 1] & 1 = 1 THEN ' DESC NULLS LAST'
                         WHEN x.indoption[k - 1] & 2 = 2 THEN ' NULLS FIRST'
                         ELSE ''
                       END
             FROM generate_series(1, x.indnkeyatts) AS k
             ORDER BY k),
       pg_catalog.pg_get_expr(x.indpred, x.indrelid, true),
       pg_catalog.pg_get_indexdef(x.indexrelid),
       EXISTS (SELECT 1 FROM pg_catalog.pg_constraint con
               WHERE con.conindid = x.indexrelid AND con.conrelid = x.indrelid
                 AND con.contype IN ('p', 'u', 'x')),
       x.indrelid
FROM pg_catalog.pg_index x
JOIN pg_catalog.pg_class i ON i.oid = x.indexrelid
JOIN pg_catalog.pg_am am ON am.oid = i.relam
JOIN pg_catalog.pg_class c ON c.oid = x.indrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND NOT c.relispartition
";

/// Column of the owning relation's oid in `COLUMNS_SQL`, `CONSTRAINTS_SQL` and `INDEXES_SQL`.
const COLUMNS_OWNER: usize = 9;
const CONSTRAINTS_OWNER: usize = 11;
const INDEXES_OWNER: usize = 8;

struct Relation {
    oid: u32,
    name: String,
    relkind: String,
    comment: Option<String>,
}

pub(super) async fn read(
    session: &PostgresSession,
    schema: &str,
) -> Result<SchemaDiagram, DriverError> {
    let to_driver_error = |error: tokio_postgres::Error| errors::map_error(&error, Phase::Session);
    let by_schema: [&(dyn ToSql + Sync); 1] = [&schema];
    let (relations, columns, constraints, indexes) = futures_util::try_join!(
        session.client.query(RELATIONS_SQL, &by_schema),
        session.client.query(COLUMNS_SQL, &by_schema),
        session.client.query(CONSTRAINTS_SQL, &by_schema),
        session.client.query(INDEXES_SQL, &by_schema),
    )
    .map_err(to_driver_error)?;
    let relations = decode(&relations, relation).map_err(to_driver_error)?;
    let columns = owned(&columns, column_row, COLUMNS_OWNER).map_err(to_driver_error)?;
    let constraints =
        owned(&constraints, constraint_row, CONSTRAINTS_OWNER).map_err(to_driver_error)?;
    let indexes = owned(&indexes, index_row, INDEXES_OWNER).map_err(to_driver_error)?;
    Ok(assemble(schema, relations, columns, constraints, indexes))
}

fn relation(row: &Row) -> Result<Relation, tokio_postgres::Error> {
    Ok(Relation {
        oid: row.try_get(0)?,
        name: row.try_get(1)?,
        relkind: row.try_get(2)?,
        comment: row.try_get(3)?,
    })
}

/// Rows grouped by the relation that owns them (the oid in column `owner`), in query order.
fn owned<T>(
    rows: &[Row],
    read: fn(&Row) -> Result<T, tokio_postgres::Error>,
    owner: usize,
) -> Result<HashMap<u32, Vec<T>>, tokio_postgres::Error> {
    let mut grouped: HashMap<u32, Vec<T>> = HashMap::new();
    for row in rows {
        let oid: u32 = row.try_get(owner)?;
        grouped.entry(oid).or_default().push(read(row)?);
    }
    Ok(grouped)
}

fn assemble(
    schema: &str,
    mut relations: Vec<Relation>,
    mut columns: HashMap<u32, Vec<ColumnRow>>,
    mut constraints: HashMap<u32, Vec<ConstraintRow>>,
    mut indexes: HashMap<u32, Vec<IndexRow>>,
) -> SchemaDiagram {
    relations.sort_by(|left, right| left.name.cmp(&right.name));
    let mut foreign_keys: Vec<ForeignKey> = Vec::new();
    let tables = relations
        .into_iter()
        .map(|relation| {
            let constraints = constraints.remove(&relation.oid).unwrap_or_default();
            let primary_key = primary_key_of(&constraints);
            foreign_keys.extend(
                constraints
                    .iter()
                    .filter(|constraint| constraint.kind == "f")
                    .map(|constraint| foreign_key(schema, &relation.name, constraint)),
            );
            DiagramTable {
                columns: structure_columns(
                    &columns.remove(&relation.oid).unwrap_or_default(),
                    primary_key.as_ref(),
                ),
                indexes: table_indexes(indexes.remove(&relation.oid).unwrap_or_default()),
                primary_key,
                kind: rows::relation_kind(&relation.relkind),
                comment: relation.comment,
                name: relation.name,
            }
        })
        .collect();
    foreign_keys.sort_by(|left, right| (&left.table, &left.name).cmp(&(&right.table, &right.name)));
    SchemaDiagram {
        schema: schema.to_owned(),
        tables,
        foreign_keys,
    }
}
