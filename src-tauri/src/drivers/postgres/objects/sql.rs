//! Catalog queries for a schema's routines, sequences and enum types. Each takes the schema name as `$1`.
//! Objects that belong to an extension (a `pg_depend` row with `deptype = 'e'`) are left out: they come
//! with `CREATE EXTENSION`, and `pg_dump` skips them for the same reason.

/// Functions (`f`), window functions (`w`) and procedures (`p`). Aggregates are left out:
/// `pg_get_functiondef` cannot print them.
pub(super) const ROUTINES_SQL: &str = r"
SELECT p.proname::text,
       p.prokind::text,
       pg_catalog.pg_get_function_arguments(p.oid),
       pg_catalog.oidvectortypes(p.proargtypes),
       pg_catalog.pg_get_function_result(p.oid),
       l.lanname::text
FROM pg_catalog.pg_proc p
JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
JOIN pg_catalog.pg_language l ON l.oid = p.prolang
WHERE n.nspname = $1
  AND p.prokind IN ('f', 'w', 'p')
  AND NOT EXISTS (
    SELECT 1 FROM pg_catalog.pg_depend d
    WHERE d.classid = 'pg_catalog.pg_proc'::regclass AND d.objid = p.oid AND d.deptype = 'e'
  )
";

/// Sequences, with the column a `serial` owns them through (`deptype = 'a'`). Identity sequences
/// (`deptype = 'i'`) are left out: they are part of their column. `last_value` needs a privilege on the
/// sequence, checked the way the `pg_sequences` view does.
pub(super) const SEQUENCES_SQL: &str = r"
SELECT c.relname::text,
       s.seqtypid::regtype::text,
       s.seqincrement::text,
       CASE WHEN pg_catalog.has_sequence_privilege(c.oid, 'SELECT,USAGE')
            THEN pg_catalog.pg_sequence_last_value(c.oid)::text END,
       tn.nspname::text,
       t.relname::text,
       a.attname::text
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_sequence s ON s.seqrelid = c.oid
LEFT JOIN pg_catalog.pg_depend d
  ON d.classid = 'pg_catalog.pg_class'::regclass AND d.objid = c.oid
 AND d.refclassid = 'pg_catalog.pg_class'::regclass AND d.deptype = 'a'
LEFT JOIN pg_catalog.pg_class t ON t.oid = d.refobjid
LEFT JOIN pg_catalog.pg_namespace tn ON tn.oid = t.relnamespace
LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid
WHERE n.nspname = $1
  AND c.relkind = 'S'
  AND NOT EXISTS (
    SELECT 1 FROM pg_catalog.pg_depend x
    WHERE x.classid = 'pg_catalog.pg_class'::regclass AND x.objid = c.oid AND x.deptype IN ('e', 'i')
  )
";

/// Enum types with their labels in declaration order (an enum may have none).
pub(super) const ENUMS_SQL: &str = r"
SELECT t.typname::text,
       COALESCE(
         array_agg(e.enumlabel::text ORDER BY e.enumsortorder) FILTER (WHERE e.oid IS NOT NULL),
         '{}'
       )
FROM pg_catalog.pg_type t
JOIN pg_catalog.pg_namespace n ON n.oid = t.typnamespace
LEFT JOIN pg_catalog.pg_enum e ON e.enumtypid = t.oid
WHERE n.nspname = $1
  AND t.typtype = 'e'
  AND NOT EXISTS (
    SELECT 1 FROM pg_catalog.pg_depend d
    WHERE d.classid = 'pg_catalog.pg_type'::regclass AND d.objid = t.oid AND d.deptype = 'e'
  )
GROUP BY t.oid, t.typname
";

/// One routine's `CREATE OR REPLACE`, comment and `COMMENT ON` target. `$3` is the `prokind`s of the asked
/// kind; `$4` the signature (`oidvectortypes`), or NULL for any overload.
pub(super) const ROUTINE_DEFINITION_SQL: &str = r"
SELECT pg_catalog.pg_get_functiondef(p.oid),
       pg_catalog.quote_literal(pg_catalog.obj_description(p.oid, 'pg_proc')),
       pg_catalog.quote_ident(n.nspname) || '.' || pg_catalog.quote_ident(p.proname)
         || '(' || pg_catalog.pg_get_function_identity_arguments(p.oid) || ')'
FROM pg_catalog.pg_proc p
JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
WHERE n.nspname = $1
  AND p.proname = $2
  AND p.prokind = ANY($3::text[])
  AND ($4::text IS NULL OR pg_catalog.oidvectortypes(p.proargtypes) = $4)
LIMIT 2
";

/// Everything a `CREATE SEQUENCE` needs, with names and the comment already quoted.
pub(super) const SEQUENCE_DEFINITION_SQL: &str = r"
SELECT pg_catalog.quote_ident(n.nspname) || '.' || pg_catalog.quote_ident(c.relname),
       s.seqtypid::regtype::text,
       s.seqstart::text,
       s.seqincrement::text,
       s.seqmin::text,
       s.seqmax::text,
       s.seqcache::text,
       s.seqcycle,
       pg_catalog.quote_ident(tn.nspname) || '.' || pg_catalog.quote_ident(t.relname)
         || '.' || pg_catalog.quote_ident(a.attname),
       pg_catalog.quote_literal(pg_catalog.obj_description(c.oid, 'pg_class'))
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_sequence s ON s.seqrelid = c.oid
LEFT JOIN pg_catalog.pg_depend d
  ON d.classid = 'pg_catalog.pg_class'::regclass AND d.objid = c.oid
 AND d.refclassid = 'pg_catalog.pg_class'::regclass AND d.deptype = 'a'
LEFT JOIN pg_catalog.pg_class t ON t.oid = d.refobjid
LEFT JOIN pg_catalog.pg_namespace tn ON tn.oid = t.relnamespace
LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid
WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind = 'S'
";

/// An enum type's quoted name, quoted labels in order and quoted comment.
pub(super) const ENUM_DEFINITION_SQL: &str = r"
SELECT pg_catalog.quote_ident(n.nspname) || '.' || pg_catalog.quote_ident(t.typname),
       COALESCE(
         array_agg(pg_catalog.quote_literal(e.enumlabel::text) ORDER BY e.enumsortorder)
           FILTER (WHERE e.oid IS NOT NULL),
         '{}'
       ),
       pg_catalog.quote_literal(pg_catalog.obj_description(t.oid, 'pg_type'))
FROM pg_catalog.pg_type t
JOIN pg_catalog.pg_namespace n ON n.oid = t.typnamespace
LEFT JOIN pg_catalog.pg_enum e ON e.enumtypid = t.oid
WHERE n.nspname = $1 AND t.typname = $2 AND t.typtype = 'e'
GROUP BY n.nspname, t.oid, t.typname
";

/// The `CREATE TRIGGER` of a trigger of a table, as the server prints it (no `;`).
pub(super) const TRIGGER_DEFINITION_SQL: &str = r"
SELECT pg_catalog.pg_get_triggerdef(t.oid, true)
FROM pg_catalog.pg_trigger t
JOIN pg_catalog.pg_class c ON c.oid = t.tgrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = $1 AND c.relname = $2 AND t.tgname = $3 AND NOT t.tgisinternal
";
