//! Checks a statement's facts against the catalog. Every rule here leans the same way: when anything could
//! make a name valid (a table created in the script, a source whose columns are unknown, a scope the parser
//! did not fully follow), the name is not reported.

use super::catalog::{CatalogIndex, Columns};
use super::declarations::Declarations;
use super::facts::{ColumnFact, Facts, Scope, Source, TableFact};
use super::rules::Rules;
use super::syntax::Finding;
use super::types::{CatalogTable, SqlProblem};

pub(super) struct Resolver<'a, R: Rules> {
    pub(super) rules: &'a R,
    pub(super) catalog: &'a CatalogIndex,
    /// What the script's other statements create, change or mention: never reported.
    pub(super) declared: &'a Declarations,
    /// The script changes the default schema or search path, so an unqualified name may point anywhere.
    pub(super) path_changed: bool,
    pub(super) findings: Vec<Finding>,
    pub(super) needed: Vec<CatalogTable>,
}

impl<R: Rules> Resolver<'_, R> {
    pub(super) fn check(&mut self, facts: &Facts) {
        for table in &facts.tables {
            self.check_table(table);
        }
        for column in &facts.columns {
            if column.qualifier.is_empty() {
                self.check_unqualified(facts, column);
            } else {
                self.check_qualified(facts, column);
            }
        }
    }

    fn is_declared(&self, name: &str) -> bool {
        self.declared.names.contains(&name.to_lowercase())
    }

    fn check_table(&mut self, fact: &TableFact) {
        if self.is_declared(&fact.table) {
            return;
        }
        let Some((schema, schema_start, schema_end)) = &fact.schema else {
            if self.rules.is_system_table(&fact.table)
                || self.path_changed
                || self.catalog.has_table_anywhere(&fact.table)
            {
                return;
            }
            self.findings.push((
                fact.start,
                fact.end,
                SqlProblem::UnknownTable {
                    schema: None,
                    table: fact.table.clone(),
                },
            ));
            return;
        };
        if self.rules.is_system_schema(schema) || self.is_declared(schema) {
            return;
        }
        if !self.catalog.has_schema(schema) {
            if self.rules.catalog_lists_every_schema() {
                self.findings.push((
                    *schema_start,
                    *schema_end,
                    SqlProblem::UnknownSchema {
                        schema: schema.clone(),
                    },
                ));
            }
            return;
        }
        if self.catalog.table(Some(schema), &fact.table).is_none() {
            self.findings.push((
                fact.start,
                fact.end,
                SqlProblem::UnknownTable {
                    schema: Some(schema.clone()),
                    table: fact.table.clone(),
                },
            ));
        }
    }

    /// `q.column`: `q` must be a table or alias in reach, and the column one of its columns.
    fn check_qualified(&mut self, facts: &Facts, fact: &ColumnFact) {
        let chain = facts.chain(fact.scope);
        let found = chain.iter().find_map(|scope| {
            scope
                .sources
                .iter()
                .find_map(|source| matches(source, &fact.qualifier))
        });
        let Some(found) = found else {
            self.report_qualifier(&chain, fact);
            return;
        };
        let Some(source) = found else {
            return;
        };
        if fact.name == "*" || self.is_hidden_or_declared(&fact.name) {
            return;
        }
        if self.has_column(source, &fact.name) == Some(false) {
            self.findings.push((
                fact.start,
                fact.end,
                SqlProblem::UnknownColumn {
                    column: fact.name.clone(),
                    tables: vec![fact.qualifier.join(".")],
                },
            ));
        }
    }

    /// A qualifier no source in reach answers to. Only a one-part qualifier in fully understood scopes is
    /// reported: `a.b.c` may name a schema and a table the query reaches some other way.
    fn report_qualifier(&mut self, chain: &[&Scope], fact: &ColumnFact) {
        let [qualifier] = fact.qualifier.as_slice() else {
            return;
        };
        if !chain.iter().all(|scope| scope.complete)
            || self.is_declared(qualifier)
            || self.rules.is_system_schema(qualifier)
            || ["excluded", "new", "old"].contains(&qualifier.to_lowercase().as_str())
        {
            return;
        }
        self.findings.push((
            fact.start,
            fact.qualifier_end,
            SqlProblem::UnknownQualifier {
                name: qualifier.clone(),
            },
        ));
    }

    /// A bare column: it must be a column of some source in reach, unless it names an output, a source or
    /// something the script declares.
    fn check_unqualified(&mut self, facts: &Facts, fact: &ColumnFact) {
        let chain = facts.chain(fact.scope);
        if !chain.iter().all(|scope| scope.complete) || self.is_hidden_or_declared(&fact.name) {
            return;
        }
        let name = fact.name.to_lowercase();
        let sources: Vec<&Source> = chain.iter().flat_map(|scope| &scope.sources).collect();
        if sources.is_empty() {
            return;
        }
        let names_something = chain
            .iter()
            .flat_map(|scope| &scope.outputs)
            .chain(sources.iter().filter_map(|source| match source {
                Source::Table { table, .. } => Some(table),
                Source::Derived { .. } => None,
            }))
            .map(String::as_str)
            .chain(sources.iter().filter_map(|source| source.reference_name()))
            .any(|known| known.to_lowercase() == name);
        if names_something {
            return;
        }
        // Asked of every source, so the columns of each table are requested even when one already answers.
        let answers: Vec<Option<bool>> = sources
            .iter()
            .map(|source| self.has_column(source, &fact.name))
            .collect();
        if answers.iter().any(|answer| *answer != Some(false)) {
            return;
        }
        let tables = sources
            .iter()
            .filter_map(|source| source.reference_name().map(str::to_owned))
            .collect();
        self.findings.push((
            fact.start,
            fact.end,
            SqlProblem::UnknownColumn {
                column: fact.name.clone(),
                tables,
            },
        ));
    }

    fn is_hidden_or_declared(&self, column: &str) -> bool {
        self.rules
            .hidden_columns()
            .iter()
            .any(|hidden| column.eq_ignore_ascii_case(hidden))
            || self.is_declared(column)
    }

    /// Whether `source` has the column `name`: `None` when its columns are not known (yet).
    fn has_column(&mut self, source: &Source, name: &str) -> Option<bool> {
        let name = name.to_lowercase();
        match source {
            Source::Derived { columns, .. } => columns
                .as_ref()
                .map(|columns| columns.iter().any(|column| column.to_lowercase() == name)),
            Source::Table { schema, table, .. } => {
                if self.declared.created.contains(&table.to_lowercase())
                    || self.rules.is_system_table(table)
                {
                    return None;
                }
                if schema
                    .as_deref()
                    .is_some_and(|schema| self.rules.is_system_schema(schema))
                {
                    return None;
                }
                if schema.is_none() && self.path_changed {
                    return None;
                }
                let found = self.catalog.table(schema.as_deref(), table)?;
                match self.catalog.columns(found) {
                    Columns::Known(columns) => Some(columns.contains(&name)),
                    Columns::NotLoaded(table) => {
                        if !self.needed.contains(&table) {
                            self.needed.push(table);
                        }
                        None
                    }
                    Columns::Unknown => None,
                }
            }
        }
    }
}

/// Whether `source` answers to `qualifier`: `None` when it does not, `Some(Some(source))` when its columns
/// can be checked, `Some(None)` when it answers but should not be checked (a table referred to by its name
/// although it has an alias, which some engines reject and others accept).
fn matches<'s>(source: &'s Source, qualifier: &[String]) -> Option<Option<&'s Source>> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    match (source, qualifier) {
        (
            Source::Table {
                alias: Some(alias), ..
            },
            [name],
        ) if same(alias, name) => Some(Some(source)),
        (Source::Table { alias, table, .. }, [name]) if same(table, name) => {
            Some(alias.is_none().then_some(source))
        }
        (
            Source::Table {
                schema: Some(schema),
                table,
                ..
            },
            [qualifier_schema, name],
        ) if same(schema, qualifier_schema) && same(table, name) => Some(Some(source)),
        (
            Source::Derived {
                name: Some(derived),
                ..
            },
            [name],
        ) if same(derived, name) => Some(Some(source)),
        _ => None,
    }
}
