//! The catalog queries behind a PostgreSQL backup. Each returns finished statements as text, built by the
//! server from `pg_catalog` with its own `quote_ident`, `format_type` and `pg_get_*def`, so names, types and
//! expressions are written exactly as PostgreSQL would write them. They run with an empty `search_path`
//! (see `begin_backup`), which makes those functions qualify every name outside `pg_catalog`.
//!
//! `$1` is the schema to back up, or NULL for every schema of the database. `{scope}` is the condition on
//! the namespace `n`, and `{member}` tells an object an extension installed (those come back with
//! `CREATE EXTENSION`, as in `pg_dump`).

/// The condition every query puts on its namespace `n`: a user schema, and the asked one when one was.
const SCOPE: &str = "n.nspname !~ '^pg_' AND n.nspname <> 'information_schema' \
                     AND ($1::text IS NULL OR n.nspname = $1::text)";

/// Fills `{scope}` and every `{member:<catalog>:<alias>}` of a query.
pub(super) fn scoped(query: &str) -> String {
    let mut sql = query.replace("{scope}", SCOPE);
    while let Some(start) = sql.find("{member:") {
        let Some(length) = sql[start..].find('}') else {
            break;
        };
        let end = start + length;
        let mut parts = sql[start + "{member:".len()..end].split(':');
        let (catalog, alias) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let condition = format!(
            "EXISTS (SELECT 1 FROM pg_depend x WHERE x.classid = 'pg_catalog.{catalog}'::regclass \
             AND x.objid = {alias}.oid AND x.deptype = 'e')"
        );
        sql.replace_range(start..=end, &condition);
    }
    sql
}

pub(super) const SERVER_SQL: &str =
    "SELECT 'PostgreSQL ' || current_setting('server_version'), current_database()::text";

/// `CREATE SCHEMA` for each schema in scope.
pub(super) const SCHEMAS_SQL: &str = r"
SELECT 'CREATE SCHEMA IF NOT EXISTS ' || quote_ident(n.nspname)
FROM pg_namespace n
WHERE {scope} AND NOT {member:pg_namespace:n}
ORDER BY n.nspname
";

/// Each extension, and the schema it lives in when that is a user schema outside the scope.
pub(super) const EXTENSIONS_SQL: &str = r"
SELECT CASE WHEN n.nspname !~ '^pg_' AND n.nspname <> 'public'
            THEN 'CREATE SCHEMA IF NOT EXISTS ' || quote_ident(n.nspname) END,
       'CREATE EXTENSION IF NOT EXISTS ' || quote_ident(e.extname) || ' WITH SCHEMA ' || quote_ident(n.nspname)
FROM pg_extension e
JOIN pg_namespace n ON n.oid = e.extnamespace
WHERE e.extname <> 'plpgsql'
ORDER BY e.oid
";

/// Enum types, domains and composite types, in creation order: a type that uses another was created after it.
pub(super) const TYPES_SQL: &str = r"
SELECT CASE t.typtype
  WHEN 'e' THEN
    'CREATE TYPE ' || quote_ident(n.nspname) || '.' || quote_ident(t.typname) || ' AS ENUM ('
    || coalesce((SELECT string_agg(quote_literal(e.enumlabel), ', ' ORDER BY e.enumsortorder)
                 FROM pg_enum e WHERE e.enumtypid = t.oid), '')
    || ')'
  WHEN 'd' THEN
    'CREATE DOMAIN ' || quote_ident(n.nspname) || '.' || quote_ident(t.typname)
    || ' AS ' || format_type(t.typbasetype, t.typtypmod)
    || coalesce(' DEFAULT ' || pg_get_expr(t.typdefaultbin, 0), '')
    || CASE WHEN t.typnotnull THEN ' NOT NULL' ELSE '' END
    || coalesce((SELECT string_agg(' CONSTRAINT ' || quote_ident(c.conname) || ' ' || pg_get_constraintdef(c.oid),
                                   '' ORDER BY c.conname)
                 FROM pg_constraint c WHERE c.contypid = t.oid AND c.contype = 'c'), '')
  ELSE
    'CREATE TYPE ' || quote_ident(n.nspname) || '.' || quote_ident(t.typname) || ' AS ('
    || coalesce((SELECT string_agg(quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod),
                                   ', ' ORDER BY a.attnum)
                 FROM pg_attribute a
                 WHERE a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped), '')
    || ')'
  END
FROM pg_type t
JOIN pg_namespace n ON n.oid = t.typnamespace
WHERE {scope} AND NOT {member:pg_type:t}
  AND (t.typtype IN ('e', 'd')
       OR (t.typtype = 'c' AND (SELECT c.relkind FROM pg_class c WHERE c.oid = t.typrelid) = 'c'))
ORDER BY t.oid
";

/// Sequences that are objects of their own. An identity column's sequence is part of its column.
pub(super) const SEQUENCES_SQL: &str = r"
SELECT 'CREATE SEQUENCE ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || ' AS ' || format_type(s.seqtypid, NULL)
       || ' START WITH ' || s.seqstart || ' INCREMENT BY ' || s.seqincrement
       || ' MINVALUE ' || s.seqmin || ' MAXVALUE ' || s.seqmax || ' CACHE ' || s.seqcache
       || CASE WHEN s.seqcycle THEN ' CYCLE' ELSE '' END
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_sequence s ON s.seqrelid = c.oid
WHERE {scope} AND c.relkind = 'S' AND NOT {member:pg_class:c}
  AND NOT EXISTS (SELECT 1 FROM pg_depend i
                  WHERE i.classid = 'pg_class'::regclass AND i.objid = c.oid AND i.deptype = 'i')
ORDER BY c.oid
";

/// Where every sequence stands, identity ones included: the value the next `nextval` continues from.
pub(super) const SEQUENCE_VALUES_SQL: &str = r"
SELECT 'SELECT pg_catalog.setval('
       || quote_literal(quote_ident(n.nspname) || '.' || quote_ident(c.relname)) || ', '
       || coalesce(pg_sequence_last_value(c.oid), s.seqstart) || ', '
       || (pg_sequence_last_value(c.oid) IS NOT NULL) || ')'
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_sequence s ON s.seqrelid = c.oid
WHERE {scope} AND c.relkind = 'S' AND NOT {member:pg_class:c}
ORDER BY n.nspname, c.relname
";

/// The column a `serial` sequence belongs to, so dropping the column drops it.
pub(super) const SEQUENCE_OWNERS_SQL: &str = r"
SELECT 'ALTER SEQUENCE ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || ' OWNED BY ' || quote_ident(tn.nspname) || '.' || quote_ident(t.relname) || '.' || quote_ident(a.attname)
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_depend d ON d.classid = 'pg_class'::regclass AND d.objid = c.oid
                AND d.refclassid = 'pg_class'::regclass AND d.deptype = 'a'
JOIN pg_class t ON t.oid = d.refobjid
JOIN pg_namespace tn ON tn.oid = t.relnamespace
JOIN pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid
WHERE {scope} AND c.relkind = 'S' AND NOT {member:pg_class:c}
ORDER BY n.nspname, c.relname
";

/// Functions and procedures with `pg_get_functiondef`, and whether each needs a table to exist first (its
/// arguments or result use a table's row type, or its SQL body was parsed against tables): those are created
/// after the tables, the rest before, since defaults and checks may call them.
pub(super) const ROUTINES_SQL: &str = r"
SELECT pg_get_functiondef(p.oid),
       EXISTS (SELECT 1 FROM pg_depend d
               LEFT JOIN pg_type dt ON d.refclassid = 'pg_type'::regclass AND dt.oid = d.refobjid
               LEFT JOIN pg_class dc ON dc.oid = dt.typrelid
               WHERE d.classid = 'pg_proc'::regclass AND d.objid = p.oid AND d.deptype = 'n'
                 AND (d.refclassid = 'pg_class'::regclass OR dc.relkind IN ('r', 'p', 'v', 'm', 'f')))
FROM pg_proc p
JOIN pg_namespace n ON n.oid = p.pronamespace
WHERE {scope} AND p.prokind IN ('f', 'w', 'p') AND NOT {member:pg_proc:p}
ORDER BY p.oid
";

/// `CREATE TABLE` for every table, partitioned table and partition, without the keys and foreign keys (they
/// come after the rows). Parents come before their partitions.
pub(super) const TABLES_SQL: &str = r"
WITH RECURSIVE nesting(oid, level) AS (
  SELECT c.oid, 0 FROM pg_class c WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition
  UNION ALL
  SELECT i.inhrelid, p.level + 1
  FROM pg_inherits i
  JOIN nesting p ON p.oid = i.inhparent
  JOIN pg_class c ON c.oid = i.inhrelid AND c.relispartition
)
SELECT 'CREATE ' || CASE c.relpersistence WHEN 'u' THEN 'UNLOGGED ' ELSE '' END || 'TABLE '
       || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || CASE WHEN c.relispartition THEN
            ' PARTITION OF '
            || (SELECT quote_ident(pn.nspname) || '.' || quote_ident(pc.relname)
                FROM pg_inherits i
                JOIN pg_class pc ON pc.oid = i.inhparent
                JOIN pg_namespace pn ON pn.oid = pc.relnamespace
                WHERE i.inhrelid = c.oid)
            || ' ' || pg_get_expr(c.relpartbound, c.oid)
          ELSE
            ' (' || coalesce(
              (SELECT string_agg(line, ',' ORDER BY rank, position) FROM (
                 SELECT 0 AS rank, a.attnum AS position,
                        E'\n    ' || quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod)
                        || CASE WHEN a.attcollation <> t.typcollation AND co.collname IS NOT NULL
                                THEN ' COLLATE ' || quote_ident(con.nspname) || '.' || quote_ident(co.collname)
                                ELSE '' END
                        || CASE
                             WHEN a.attidentity IN ('a', 'd') THEN
                               ' GENERATED ' || CASE a.attidentity WHEN 'a' THEN 'ALWAYS' ELSE 'BY DEFAULT' END
                               || ' AS IDENTITY'
                               || coalesce(
                                    (SELECT ' (SEQUENCE NAME ' || quote_ident(sn.nspname) || '.' || quote_ident(sc.relname)
                                            || ' START WITH ' || s.seqstart || ' INCREMENT BY ' || s.seqincrement
                                            || ' MINVALUE ' || s.seqmin || ' MAXVALUE ' || s.seqmax
                                            || ' CACHE ' || s.seqcache
                                            || CASE WHEN s.seqcycle THEN ' CYCLE' ELSE '' END || ')'
                                     FROM pg_depend sd
                                     JOIN pg_sequence s ON s.seqrelid = sd.objid
                                     JOIN pg_class sc ON sc.oid = s.seqrelid
                                     JOIN pg_namespace sn ON sn.oid = sc.relnamespace
                                     WHERE sd.classid = 'pg_class'::regclass AND sd.refclassid = 'pg_class'::regclass
                                       AND sd.refobjid = a.attrelid AND sd.refobjsubid = a.attnum
                                       AND sd.deptype = 'i'
                                     LIMIT 1), '')
                             WHEN a.attgenerated = 's' THEN
                               ' GENERATED ALWAYS AS (' || pg_get_expr(d.adbin, d.adrelid) || ') STORED'
                             WHEN a.attgenerated <> '' THEN
                               ' GENERATED ALWAYS AS (' || pg_get_expr(d.adbin, d.adrelid) || ')'
                             ELSE coalesce(' DEFAULT ' || pg_get_expr(d.adbin, d.adrelid), '')
                           END
                        || CASE WHEN a.attnotnull THEN ' NOT NULL' ELSE '' END AS line
                 FROM pg_attribute a
                 JOIN pg_type t ON t.oid = a.atttypid
                 LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
                 LEFT JOIN pg_collation co ON co.oid = a.attcollation
                 LEFT JOIN pg_namespace con ON con.oid = co.collnamespace
                 WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
                 UNION ALL
                 SELECT 1, row_number() OVER (ORDER BY k.conname),
                        E'\n    CONSTRAINT ' || quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid)
                 FROM pg_constraint k
                 WHERE k.conrelid = c.oid AND k.contype = 'c'
               ) lines), '')
            || E'\n)'
          END
       || coalesce(' PARTITION BY ' || pg_get_partkeydef(c.oid), '')
FROM pg_class c
JOIN nesting ON nesting.oid = c.oid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND NOT {member:pg_class:c}
  AND (c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
ORDER BY nesting.level, c.oid
";

/// How each table's rows are read and written back. A value travels as the type's own text form, quoted by
/// the server (`quote_nullable`), and the `INSERT` lets the server parse it as the column's type again.
/// Generated columns are left out (the server computes them), and a partitioned table holds no rows of its
/// own. The `SELECT` is NULL for a table with no column to insert.
pub(super) const TABLE_ROWS_SQL: &str = r"
SELECT n.nspname || '.' || c.relname,
       'SELECT ' || string_agg('quote_nullable(' || quote_ident(a.attname) || '::text)', ', ' ORDER BY a.attnum)
       || ' FROM ONLY ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname),
       'INSERT INTO ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || ' (' || string_agg(quote_ident(a.attname), ', ' ORDER BY a.attnum) || ')'
       || CASE WHEN bool_or(a.attidentity = 'a') THEN ' OVERRIDING SYSTEM VALUE' ELSE '' END
       || ' VALUES'
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN pg_attribute a
  ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped AND a.attgenerated = ''
WHERE {scope} AND c.relkind = 'r' AND NOT {member:pg_class:c}
  AND (c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
GROUP BY c.oid, n.nspname, c.relname
ORDER BY n.nspname, c.relname
";

/// Primary keys, unique and exclusion constraints, added once the rows are in. A partition's copy of its
/// parent's constraint comes with the parent's.
pub(super) const KEYS_SQL: &str = r"
SELECT 'ALTER TABLE ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || ' ADD CONSTRAINT ' || quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid)
FROM pg_constraint k
JOIN pg_class c ON c.oid = k.conrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND k.contype IN ('p', 'u', 'x') AND k.conparentid = 0 AND NOT {member:pg_class:c}
  AND (c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
ORDER BY CASE k.contype WHEN 'p' THEN 0 ELSE 1 END, k.oid
";

/// Foreign keys, last of the constraints: by then every table has its rows and its keys.
pub(super) const FOREIGN_KEYS_SQL: &str = r"
SELECT 'ALTER TABLE ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || ' ADD CONSTRAINT ' || quote_ident(k.conname) || ' ' || pg_get_constraintdef(k.oid)
FROM pg_constraint k
JOIN pg_class c ON c.oid = k.conrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND k.contype = 'f' AND k.conparentid = 0 AND NOT {member:pg_class:c}
  AND (c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
ORDER BY k.oid
";

/// Indexes that no constraint owns, on tables and materialized views. A partition's copy of its parent's
/// index comes with the parent's, so the parent's is created on the whole tree, not `ONLY` on itself.
pub(super) const INDEXES_SQL: &str = r"
SELECT CASE WHEN c.relkind = 'p' THEN replace(pg_get_indexdef(x.indexrelid), ' ON ONLY ', ' ON ')
            ELSE pg_get_indexdef(x.indexrelid) END
FROM pg_index x
JOIN pg_class i ON i.oid = x.indexrelid
JOIN pg_class c ON c.oid = x.indrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND c.relkind IN ('r', 'p', 'm') AND NOT i.relispartition AND NOT {member:pg_class:c}
  AND (c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits h WHERE h.inhrelid = c.oid))
  AND NOT EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conindid = x.indexrelid AND k.contype IN ('p', 'u', 'x'))
ORDER BY i.oid
";

/// Views and materialized views: the oid, the `CREATE` and, for a materialized view that holds rows, the
/// `REFRESH` that fills it.
pub(super) const VIEWS_SQL: &str = r"
SELECT c.oid,
       'CREATE ' || CASE c.relkind WHEN 'm' THEN 'MATERIALIZED VIEW ' ELSE 'VIEW ' END
       || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || CASE WHEN c.relkind = 'v' AND c.reloptions IS NOT NULL
               THEN ' WITH (' || array_to_string(c.reloptions, ', ') || ')' ELSE '' END
       || E' AS\n' || rtrim(rtrim(pg_get_viewdef(c.oid)), ';')
       || CASE c.relkind WHEN 'm' THEN E'\nWITH NO DATA' ELSE '' END,
       CASE WHEN c.relkind = 'm' AND c.relispopulated
            THEN 'REFRESH MATERIALIZED VIEW ' || quote_ident(n.nspname) || '.' || quote_ident(c.relname) END
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND c.relkind IN ('v', 'm') AND NOT {member:pg_class:c}
ORDER BY c.oid
";

/// Which view reads which other view: `(view, the view it reads)`.
pub(super) const VIEW_DEPENDENCIES_SQL: &str = r"
SELECT DISTINCT r.ev_class, d.refobjid
FROM pg_depend d
JOIN pg_rewrite r ON r.oid = d.objid
JOIN pg_class c ON c.oid = d.refobjid AND c.relkind IN ('v', 'm')
WHERE d.classid = 'pg_rewrite'::regclass AND d.refclassid = 'pg_class'::regclass
  AND d.refobjid <> r.ev_class
";

/// User triggers. Internal ones implement foreign keys, and a partition's copy of its parent's trigger
/// comes with the parent's (`tgparentid`, read through JSON because PostgreSQL 12 has no such column).
pub(super) const TRIGGERS_SQL: &str = r"
SELECT pg_get_triggerdef(t.oid)
FROM pg_trigger t
JOIN pg_class c ON c.oid = t.tgrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND NOT t.tgisinternal AND NOT {member:pg_class:c}
  AND coalesce((to_jsonb(t) ->> 'tgparentid')::oid, 0) = 0
ORDER BY t.oid
";

/// Rewrite rules other than the one that makes a view a view.
pub(super) const RULES_SQL: &str = r"
SELECT rtrim(rtrim(pg_get_ruledef(r.oid)), ';')
FROM pg_rewrite r
JOIN pg_class c ON c.oid = r.ev_class
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND r.rulename <> '_RETURN' AND NOT {member:pg_class:c}
ORDER BY r.oid
";

/// Comments on relations, their columns and routines.
pub(super) const COMMENTS_SQL: &str = r"
SELECT 'COMMENT ON '
       || CASE WHEN d.objsubid > 0 THEN 'COLUMN '
               ELSE CASE c.relkind WHEN 'v' THEN 'VIEW ' WHEN 'm' THEN 'MATERIALIZED VIEW '
                                   WHEN 'S' THEN 'SEQUENCE ' ELSE 'TABLE ' END END
       || quote_ident(n.nspname) || '.' || quote_ident(c.relname)
       || coalesce('.' || quote_ident(a.attname), '')
       || ' IS ' || quote_literal(d.description)
FROM pg_description d
JOIN pg_class c ON c.oid = d.objoid
JOIN pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.objsubid AND d.objsubid > 0
WHERE {scope} AND d.classoid = 'pg_class'::regclass AND c.relkind IN ('r', 'p', 'v', 'm', 'S')
  AND NOT {member:pg_class:c}
  AND (c.relkind NOT IN ('r', 'p') OR c.relispartition
       OR NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
UNION ALL
SELECT 'COMMENT ON ' || CASE p.prokind WHEN 'p' THEN 'PROCEDURE ' ELSE 'FUNCTION ' END
       || quote_ident(n.nspname) || '.' || quote_ident(p.proname)
       || '(' || pg_get_function_identity_arguments(p.oid) || ') IS ' || quote_literal(d.description)
FROM pg_description d
JOIN pg_proc p ON p.oid = d.objoid
JOIN pg_namespace n ON n.oid = p.pronamespace
WHERE {scope} AND d.classoid = 'pg_proc'::regclass AND p.prokind IN ('f', 'w', 'p')
  AND NOT {member:pg_proc:p}
ORDER BY 1
";

/// What the scope holds that the backup does not recreate: `(kind, name, reason)`.
pub(super) const NOT_EXPORTED_SQL: &str = r"
SELECT 'aggregate', n.nspname || '.' || p.proname, 'aggregates are not exported'
FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
WHERE {scope} AND p.prokind = 'a' AND NOT {member:pg_proc:p}
UNION ALL
SELECT CASE t.typtype WHEN 'r' THEN 'range type' ELSE 'base type' END, n.nspname || '.' || t.typname,
       'only enum types, domains and composite types are exported'
FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
WHERE {scope} AND (t.typtype = 'r' OR (t.typtype = 'b' AND t.typcategory <> 'A')) AND NOT {member:pg_type:t}
UNION ALL
SELECT 'foreign table', n.nspname || '.' || c.relname, 'its rows live on another server'
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND c.relkind = 'f' AND NOT {member:pg_class:c}
UNION ALL
SELECT 'table', n.nspname || '.' || c.relname, 'tables that inherit from another table are not exported'
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope} AND c.relkind IN ('r', 'p') AND NOT c.relispartition AND NOT {member:pg_class:c}
  AND EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid)
UNION ALL
SELECT 'policy', n.nspname || '.' || c.relname || '.' || p.polname, 'row-level security is not exported'
FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE {scope}
UNION ALL
SELECT 'operator', n.nspname || '.' || o.oprname, 'operators are not exported'
FROM pg_operator o JOIN pg_namespace n ON n.oid = o.oprnamespace
WHERE {scope} AND NOT {member:pg_operator:o}
UNION ALL
SELECT 'collation', n.nspname || '.' || k.collname, 'collations are not exported'
FROM pg_collation k JOIN pg_namespace n ON n.oid = k.collnamespace
WHERE {scope} AND NOT {member:pg_collation:k}
UNION ALL
SELECT 'text search configuration', n.nspname || '.' || k.cfgname, 'text search objects are not exported'
FROM pg_ts_config k JOIN pg_namespace n ON n.oid = k.cfgnamespace
WHERE {scope} AND NOT {member:pg_ts_config:k}
UNION ALL
SELECT 'statistics', n.nspname || '.' || k.stxname, 'extended statistics are not exported'
FROM pg_statistic_ext k JOIN pg_namespace n ON n.oid = k.stxnamespace
WHERE {scope}
UNION ALL
SELECT 'event trigger', e.evtname::text, 'event triggers are not exported'
FROM pg_event_trigger e
WHERE $1::text IS NULL AND NOT {member:pg_event_trigger:e}
UNION ALL
SELECT 'publication', p.pubname::text, 'replication is not exported'
FROM pg_publication p
WHERE $1::text IS NULL
UNION ALL
SELECT 'foreign server', s.srvname::text, 'foreign servers are not exported'
FROM pg_foreign_server s
WHERE $1::text IS NULL AND NOT {member:pg_foreign_server:s}
UNION ALL
SELECT 'large objects', count(*)::text, 'large objects are not exported'
FROM pg_largeobject_metadata
WHERE $1::text IS NULL
HAVING count(*) > 0
ORDER BY 1, 2
";

/// Tables, views and sequences of the database outside the system schemas: what makes it not empty.
pub(super) const RELATION_COUNT_SQL: &str = r"
SELECT count(*)
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
  AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S')
  AND NOT EXISTS (SELECT 1 FROM pg_depend x WHERE x.classid = 'pg_class'::regclass
                  AND x.objid = c.oid AND x.deptype = 'e')
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_placeholder_of_every_query_is_filled() {
        for query in [
            SCHEMAS_SQL,
            TYPES_SQL,
            SEQUENCES_SQL,
            SEQUENCE_VALUES_SQL,
            SEQUENCE_OWNERS_SQL,
            ROUTINES_SQL,
            TABLES_SQL,
            TABLE_ROWS_SQL,
            KEYS_SQL,
            FOREIGN_KEYS_SQL,
            INDEXES_SQL,
            VIEWS_SQL,
            TRIGGERS_SQL,
            RULES_SQL,
            COMMENTS_SQL,
            NOT_EXPORTED_SQL,
        ] {
            let sql = scoped(query);

            assert!(!sql.contains('{'), "{sql}");
            assert!(sql.contains("$1"), "{sql}");
        }
    }

    #[test]
    fn an_extension_member_is_told_by_its_catalog_and_alias() {
        let sql = scoped("WHERE NOT {member:pg_proc:p}");

        assert_eq!(
            sql,
            "WHERE NOT EXISTS (SELECT 1 FROM pg_depend x WHERE x.classid = 'pg_catalog.pg_proc'::regclass \
             AND x.objid = p.oid AND x.deptype = 'e')"
        );
    }
}
