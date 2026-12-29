//! The scripts for sequences and enum types, which PostgreSQL cannot print itself, in `pg_dump`'s shape, and
//! the routine script around `pg_get_functiondef`. Names, labels and comments arrive already quoted by the
//! server (`quote_ident`, `quote_literal`). Pure: unit tested without a server.

/// A sequence as the catalog describes it; numbers are the server's text.
pub(super) struct SequenceParts {
    pub qualified_name: String,
    pub data_type: String,
    pub start: String,
    pub increment: String,
    pub min_value: String,
    pub max_value: String,
    pub cache: String,
    pub cycle: bool,
    /// `schema.table.column`, quoted.
    pub owned_by: Option<String>,
    /// A quoted literal.
    pub comment: Option<String>,
}

/// `pg_get_functiondef`'s `CREATE OR REPLACE` (which has no `;`), then the comment. `keyword` is `FUNCTION`
/// or `PROCEDURE`; `target` is `schema.name(arguments)`.
pub(super) fn routine_ddl(
    keyword: &str,
    definition: &str,
    target: &str,
    comment: Option<&str>,
) -> String {
    let mut script = format!("{};", definition.trim_end());
    if let Some(comment) = comment {
        script.push_str(&format!("\n\nCOMMENT ON {keyword} {target} IS {comment};"));
    }
    script
}

pub(super) fn sequence_ddl(parts: &SequenceParts) -> String {
    let name = &parts.qualified_name;
    let mut script = format!(
        "CREATE SEQUENCE {name}\n    AS {}\n    START WITH {}\n    INCREMENT BY {}\n    MINVALUE {}\n    \
         MAXVALUE {}\n    CACHE {}",
        parts.data_type,
        parts.start,
        parts.increment,
        parts.min_value,
        parts.max_value,
        parts.cache
    );
    if parts.cycle {
        script.push_str("\n    CYCLE");
    }
    script.push(';');
    if let Some(owner) = &parts.owned_by {
        script.push_str(&format!("\n\nALTER SEQUENCE {name} OWNED BY {owner};"));
    }
    if let Some(comment) = &parts.comment {
        script.push_str(&format!("\n\nCOMMENT ON SEQUENCE {name} IS {comment};"));
    }
    script
}

pub(super) fn enum_ddl(qualified_name: &str, labels: &[String], comment: Option<&str>) -> String {
    let mut script = if labels.is_empty() {
        format!("CREATE TYPE {qualified_name} AS ENUM ();")
    } else {
        format!(
            "CREATE TYPE {qualified_name} AS ENUM (\n    {}\n);",
            labels.join(",\n    ")
        )
    };
    if let Some(comment) = comment {
        script.push_str(&format!(
            "\n\nCOMMENT ON TYPE {qualified_name} IS {comment};"
        ));
    }
    script
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sequence() -> SequenceParts {
        SequenceParts {
            qualified_name: "public.order_no".into(),
            data_type: "integer".into(),
            start: "100".into(),
            increment: "5".into(),
            min_value: "1".into(),
            max_value: "2147483647".into(),
            cache: "1".into(),
            cycle: false,
            owned_by: None,
            comment: None,
        }
    }

    #[test]
    fn a_routine_ends_its_definition_with_a_semicolon() {
        let script = routine_ddl(
            "FUNCTION",
            "CREATE OR REPLACE FUNCTION public.f()\n RETURNS integer\n LANGUAGE sql\nAS $function$select 1$function$\n",
            "public.f()",
            None,
        );

        assert_eq!(
            script,
            "CREATE OR REPLACE FUNCTION public.f()\n RETURNS integer\n LANGUAGE sql\nAS $function$select 1$function$;"
        );
    }

    #[test]
    fn a_routine_comment_targets_its_signature() {
        let script = routine_ddl(
            "PROCEDURE",
            "CREATE OR REPLACE PROCEDURE public.p(a integer)\n",
            "public.p(a integer)",
            Some("'Runs it'"),
        );

        assert!(script.ends_with("\n\nCOMMENT ON PROCEDURE public.p(a integer) IS 'Runs it';"));
    }

    #[test]
    fn a_sequence_spells_out_every_option() {
        assert_eq!(
            sequence_ddl(&sequence()),
            "CREATE SEQUENCE public.order_no\n    AS integer\n    START WITH 100\n    INCREMENT BY 5\n    \
             MINVALUE 1\n    MAXVALUE 2147483647\n    CACHE 1;"
        );
    }

    #[test]
    fn a_cycling_owned_commented_sequence_adds_those_clauses() {
        let mut parts = sequence();
        parts.cycle = true;
        parts.owned_by = Some("public.orders.no".into());
        parts.comment = Some("'Order numbers'".into());

        let script = sequence_ddl(&parts);

        assert!(script.contains("CACHE 1\n    CYCLE;"));
        assert!(script.ends_with(
            "\n\nALTER SEQUENCE public.order_no OWNED BY public.orders.no;\n\n\
             COMMENT ON SEQUENCE public.order_no IS 'Order numbers';"
        ));
    }

    #[test]
    fn an_enum_lists_one_label_per_line() {
        assert_eq!(
            enum_ddl(
                "public.mood",
                &["'sad'".into(), "'it''s ok'".into()],
                Some("'How it feels'")
            ),
            "CREATE TYPE public.mood AS ENUM (\n    'sad',\n    'it''s ok'\n);\n\n\
             COMMENT ON TYPE public.mood IS 'How it feels';"
        );
    }

    #[test]
    fn an_enum_without_labels_is_still_valid_sql() {
        assert_eq!(
            enum_ddl("public.empty", &[], None),
            "CREATE TYPE public.empty AS ENUM ();"
        );
    }
}
