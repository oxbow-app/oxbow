//! The catalog queries behind `table_structure`. All of them read `pg_catalog` (which shows every relation
//! the role can see, unlike `information_schema`) and take their inputs as parameters; names meant for the
//! DDL come quoted by the server's own `quote_ident`, so keywords and mixed case are quoted exactly as
//! PostgreSQL would.

/// The relation, by schema and name: its oid, kind, comment, quoted qualified name, persistence, partition
/// key and, for views, the definition.
pub(super) const RELATION_SQL: &str = r"
SELECT c.oid, c.relkind::text, pg_catalog.obj_description(c.oid, 'pg_class'),
       pg_catalog.quote_ident(n.nspname) || '.' || pg_catalog.quote_ident(c.relname),
       c.relpersistence::text,
       pg_catalog.pg_get_partkeydef(c.oid),
       CASE WHEN c.relkind IN ('v', 'm') THEN pg_catalog.pg_get_viewdef(c.oid, true) END
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'f', 'v', 'm')
";

/// The columns in definition order. The collation is only returned when it differs from the type's default
/// (that is, when the column declares one).
pub(super) const COLUMNS_SQL: &str = r"
SELECT a.attname::text, pg_catalog.quote_ident(a.attname),
       pg_catalog.format_type(a.atttypid, a.atttypmod), NOT a.attnotnull,
       a.attidentity::text, a.attgenerated::text,
       pg_catalog.pg_get_expr(d.adbin, d.adrelid, true),
       pg_catalog.col_description(a.attrelid, a.attnum),
       CASE WHEN a.attcollation <> t.typcollation AND co.collname IS NOT NULL
            THEN pg_catalog.quote_ident(co.collname) END
FROM pg_catalog.pg_attribute a
JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
LEFT JOIN pg_catalog.pg_collation co ON co.oid = a.attcollation
WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attnum
";

/// Primary key, unique, foreign key, check and exclusion constraints declared on the relation, with their
/// columns in key order and, for foreign keys, the referenced table, columns and actions.
pub(super) const CONSTRAINTS_SQL: &str = r"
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
       con.confupdtype::text, con.confdeltype::text
FROM pg_catalog.pg_constraint con
LEFT JOIN pg_catalog.pg_class fc ON fc.oid = con.confrelid
LEFT JOIN pg_catalog.pg_namespace fn ON fn.oid = fc.relnamespace
WHERE con.conrelid = $1 AND con.contype IN ('p', 'u', 'f', 'c', 'x')
";

/// Foreign keys of any table that reference this relation.
pub(super) const REFERENCED_BY_SQL: &str = r"
SELECT con.conname::text, n.nspname::text, c.relname::text,
       ARRAY(SELECT a.attname::text
             FROM unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord)
             JOIN pg_catalog.pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum
             ORDER BY k.ord),
       ARRAY(SELECT a.attname::text
             FROM unnest(con.confkey) WITH ORDINALITY AS k(attnum, ord)
             JOIN pg_catalog.pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.attnum
             ORDER BY k.ord),
       con.confupdtype::text, con.confdeltype::text
FROM pg_catalog.pg_constraint con
JOIN pg_catalog.pg_class c ON c.oid = con.conrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE con.confrelid = $1 AND con.contype = 'f'
";

/// Every index of the relation. Key columns come one by one from `pg_get_indexdef(oid, k, true)` (a column
/// name or an expression) plus the sort options from `indoption` (bit 0 `DESC`, bit 1 `NULLS FIRST`),
/// leaving out the defaults (`NULLS LAST` ascending, `NULLS FIRST` descending). `INCLUDE` columns are not
/// keys and are left out of the list (the definition has them).
pub(super) const INDEXES_SQL: &str = r"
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
                 AND con.contype IN ('p', 'u', 'x'))
FROM pg_catalog.pg_index x
JOIN pg_catalog.pg_class i ON i.oid = x.indexrelid
JOIN pg_catalog.pg_am am ON am.oid = i.relam
WHERE x.indrelid = $1
";

/// User triggers (internal ones implement foreign keys and are left out).
pub(super) const TRIGGERS_SQL: &str = r"
SELECT t.tgname::text, t.tgtype::int4, pg_catalog.pg_get_triggerdef(t.oid, true)
FROM pg_catalog.pg_trigger t
WHERE t.tgrelid = $1 AND NOT t.tgisinternal
";
