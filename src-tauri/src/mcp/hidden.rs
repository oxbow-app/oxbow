//! Tables and columns the user hides from agents on one connection, and how the
//! schema tools leave them out. The query checks are in `hidden_query.rs`.
//!
//! Hiding is a convenience, not a guarantee: SQL can reach a hidden column through a view, a function or the
//! catalog in ways no check on the agent's text or on result metadata can see. What does guarantee it is the
//! separate MCP user (`McpUser`) without grants on those tables or columns. Names compare case-insensitively,
//! which hides more, never less.

use serde::{Deserialize, Serialize};

use crate::domain::{
    EngineKind, ForeignKey, SchemaNode, SchemaTree, StructureColumn, TableStructure,
};
use crate::sql::named_words;

/// What `describe_table` puts in place of the DDL of a table with hidden parts: the DDL would show them.
pub(super) const HIDDEN_DDL: &str =
    "-- Not shown: this table has columns or references hidden from agents.";

/// A table or view hidden from agents, with all its columns.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenTable {
    /// The schema, or in MySQL the database.
    pub schema: String,
    pub table: String,
}

/// One column hidden from agents; the rest of its table stays visible.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenColumn {
    pub schema: String,
    pub table: String,
    pub column: String,
}

/// What one connection hides from agents. Empty hides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenObjects {
    #[serde(default)]
    pub tables: Vec<HiddenTable>,
    #[serde(default)]
    pub columns: Vec<HiddenColumn>,
}

impl HiddenObjects {
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.columns.is_empty()
    }

    /// Trimmed, without blanks or repeats, and without columns of tables hidden whole, in a stable order.
    pub(super) fn normalized(self) -> Self {
        let mut tables: Vec<HiddenTable> = self
            .tables
            .into_iter()
            .map(|table| HiddenTable {
                schema: table.schema.trim().to_owned(),
                table: table.table.trim().to_owned(),
            })
            .filter(|table| !table.schema.is_empty() && !table.table.is_empty())
            .collect();
        tables.sort();
        tables.dedup();
        let mut columns: Vec<HiddenColumn> = self
            .columns
            .into_iter()
            .map(|column| HiddenColumn {
                schema: column.schema.trim().to_owned(),
                table: column.table.trim().to_owned(),
                column: column.column.trim().to_owned(),
            })
            .filter(|column| {
                !column.schema.is_empty() && !column.table.is_empty() && !column.column.is_empty()
            })
            .filter(|column| {
                !tables.iter().any(|table| {
                    same(&table.schema, &column.schema) && same(&table.table, &column.table)
                })
            })
            .collect();
        columns.sort();
        columns.dedup();
        Self { tables, columns }
    }

    pub fn hides_table(&self, schema: &str, table: &str) -> bool {
        self.tables
            .iter()
            .any(|hidden| same(&hidden.schema, schema) && same(&hidden.table, table))
    }

    /// Whether `column` of `schema.table` is hidden, on its own or with its table.
    pub fn hides_column(&self, schema: &str, table: &str, column: &str) -> bool {
        self.hides_table(schema, table)
            || self.columns.iter().any(|hidden| {
                same(&hidden.schema, schema)
                    && same(&hidden.table, table)
                    && same(&hidden.column, column)
            })
    }

    /// `tree` without the hidden tables.
    pub fn tree(&self, tree: SchemaTree) -> SchemaTree {
        SchemaTree {
            schemas: tree
                .schemas
                .into_iter()
                .map(|schema| SchemaNode {
                    tables: schema
                        .tables
                        .into_iter()
                        .filter(|table| !self.hides_table(&schema.name, &table.name))
                        .collect(),
                    name: schema.name,
                })
                .collect(),
        }
    }

    /// `structure` (of a table that is not hidden) without its hidden columns and without every key, index,
    /// constraint, trigger or definition that names one of them or a hidden table. The DDL goes when anything
    /// does, as it would show it.
    pub fn structure(&self, engine: EngineKind, structure: TableStructure) -> TableStructure {
        if self.is_empty() {
            return structure;
        }
        let this = (structure.schema.clone(), structure.name.clone());
        let hidden_here = |column: &str| self.hides_column(&this.0, &this.1, column);
        let any_hidden_here = |columns: &[String]| columns.iter().any(|column| hidden_here(column));
        let names_hidden = |text: &str| self.names_hidden(engine, text, Some((&this.0, &this.1)));

        let before = structure.clone();
        let columns: Vec<StructureColumn> = structure
            .columns
            .into_iter()
            .filter(|column| !hidden_here(&column.name))
            .map(|column| StructureColumn {
                generated: column
                    .generated
                    .filter(|generated| !names_hidden(&generated.expression)),
                ..column
            })
            .collect();
        let view_definition = structure
            .view_definition
            .filter(|definition| !names_hidden(definition));
        let mut next = TableStructure {
            columns,
            primary_key: structure
                .primary_key
                .filter(|key| !any_hidden_here(&key.columns)),
            indexes: structure
                .indexes
                .into_iter()
                .filter(|index| !any_hidden_here(&index.columns))
                .filter(|index| !index.predicate.as_deref().is_some_and(names_hidden))
                .collect(),
            foreign_keys: structure
                .foreign_keys
                .into_iter()
                .filter(|key| !self.hides_foreign_key(key))
                .collect(),
            referenced_by: structure
                .referenced_by
                .into_iter()
                .filter(|key| !self.hides_foreign_key(key))
                .collect(),
            checks: structure
                .checks
                .into_iter()
                .filter(|check| !names_hidden(&check.expression))
                .collect(),
            uniques: structure
                .uniques
                .into_iter()
                .filter(|unique| !any_hidden_here(&unique.columns))
                .collect(),
            triggers: structure
                .triggers
                .into_iter()
                .filter(|trigger| !names_hidden(&trigger.definition))
                .collect(),
            view_definition,
            ..structure
        };
        if next != before || names_hidden(&next.ddl) {
            next.ddl = HIDDEN_DDL.to_owned();
        }
        next
    }

    /// Whether a foreign key joins a hidden table or a hidden column at either end.
    fn hides_foreign_key(&self, key: &ForeignKey) -> bool {
        key.columns
            .iter()
            .any(|column| self.hides_column(&key.schema, &key.table, column))
            || key.referenced_columns.iter().any(|column| {
                self.hides_column(&key.referenced_schema, &key.referenced_table, column)
            })
    }

    /// Whether `text` (SQL) names a hidden table, or a hidden column together with its table (or of
    /// `context`, the table the text belongs to, for checks and triggers that name their columns bare).
    pub(super) fn names_hidden(
        &self,
        engine: EngineKind,
        text: &str,
        context: Option<(&str, &str)>,
    ) -> bool {
        let words = named_words(engine, text);
        self.hidden_table_named(&words).is_some()
            || self.hidden_column_named(&words, context).is_some()
    }

    /// The first hidden table `words` name, by table name alone: a table of the same name in another schema
    /// counts too, as the words do not say which schema they mean.
    pub(super) fn hidden_table_named(&self, words: &[&str]) -> Option<&HiddenTable> {
        self.tables
            .iter()
            .find(|table| words.iter().any(|word| same(word, &table.table)))
    }

    /// The first hidden column `words` name together with its table (or that belongs to `context`).
    pub(super) fn hidden_column_named(
        &self,
        words: &[&str],
        context: Option<(&str, &str)>,
    ) -> Option<&HiddenColumn> {
        self.columns.iter().find(|column| {
            let table_named = words.iter().any(|word| same(word, &column.table))
                || context.is_some_and(|(schema, table)| {
                    same(schema, &column.schema) && same(table, &column.table)
                });
            table_named && words.iter().any(|word| same(word, &column.column))
        })
    }

    /// The first table with hidden columns that `words` name.
    pub(super) fn table_with_hidden_columns_named(&self, words: &[&str]) -> Option<&str> {
        self.columns
            .iter()
            .map(|column| column.table.as_str())
            .find(|table| words.iter().any(|word| same(word, table)))
    }
}

/// Names compare case-insensitively: PostgreSQL folds unquoted names, MySQL on macOS ignores case.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        CheckConstraint, PrimaryKey, ReferentialAction, TableIndex, TableKind, TableNode,
    };

    const PG: EngineKind = EngineKind::Postgres;

    fn hidden() -> HiddenObjects {
        HiddenObjects {
            tables: vec![HiddenTable {
                schema: "public".into(),
                table: "secrets".into(),
            }],
            columns: vec![HiddenColumn {
                schema: "public".into(),
                table: "people".into(),
                column: "ssn".into(),
            }],
        }
    }

    fn column(name: &str) -> StructureColumn {
        StructureColumn {
            name: name.into(),
            data_type: "text".into(),
            nullable: true,
            default: None,
            comment: None,
            identity: None,
            generated: None,
            on_update: None,
            collation: None,
            is_primary_key: false,
        }
    }

    fn people() -> TableStructure {
        TableStructure {
            schema: "public".into(),
            name: "people".into(),
            kind: TableKind::Table,
            comment: None,
            columns: vec![column("id"), column("ssn"), column("name")],
            primary_key: Some(PrimaryKey {
                name: "people_pkey".into(),
                columns: vec!["id".into()],
            }),
            indexes: vec![
                TableIndex {
                    name: "people_ssn".into(),
                    columns: vec!["ssn".into()],
                    unique: true,
                    primary: false,
                    method: "btree".into(),
                    predicate: None,
                },
                TableIndex {
                    name: "people_name".into(),
                    columns: vec!["name".into()],
                    unique: false,
                    primary: false,
                    method: "btree".into(),
                    predicate: None,
                },
            ],
            foreign_keys: vec![ForeignKey {
                name: "people_secret".into(),
                schema: "public".into(),
                table: "people".into(),
                columns: vec!["id".into()],
                referenced_schema: "public".into(),
                referenced_table: "secrets".into(),
                referenced_columns: vec!["id".into()],
                on_update: ReferentialAction::NoAction,
                on_delete: ReferentialAction::NoAction,
            }],
            referenced_by: Vec::new(),
            checks: vec![
                CheckConstraint {
                    name: "ssn_format".into(),
                    expression: "length(ssn) = 11".into(),
                },
                CheckConstraint {
                    name: "name_set".into(),
                    expression: "name <> ''".into(),
                },
            ],
            uniques: Vec::new(),
            triggers: Vec::new(),
            view_definition: None,
            ddl: "CREATE TABLE people (id int, ssn text, name text)".into(),
        }
    }

    #[test]
    fn hidden_tables_leave_the_tree() {
        let tree = SchemaTree {
            schemas: vec![SchemaNode {
                name: "public".into(),
                tables: vec![
                    TableNode {
                        name: "Secrets".into(),
                        kind: TableKind::Table,
                    },
                    TableNode {
                        name: "people".into(),
                        kind: TableKind::Table,
                    },
                ],
            }],
        };
        let names: Vec<String> = hidden().tree(tree).schemas[0]
            .tables
            .iter()
            .map(|table| table.name.clone())
            .collect();
        assert_eq!(names, ["people"]);
    }

    #[test]
    fn a_hidden_column_leaves_the_structure_with_everything_that_names_it() {
        let structure = hidden().structure(PG, people());
        let columns: Vec<&str> = structure.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(columns, ["id", "name"]);
        let indexes: Vec<&str> = structure.indexes.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(indexes, ["people_name"]);
        let checks: Vec<&str> = structure.checks.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(checks, ["name_set"]);
        assert!(structure.primary_key.is_some());
        assert!(
            structure.foreign_keys.is_empty(),
            "the key points at a hidden table"
        );
        assert_eq!(structure.ddl, HIDDEN_DDL);
    }

    #[test]
    fn a_structure_with_nothing_hidden_is_left_alone() {
        let structure = TableStructure {
            name: "orders".into(),
            foreign_keys: Vec::new(),
            ddl: "CREATE TABLE orders (id int, ssn text, name text)".into(),
            ..people()
        };
        assert_eq!(hidden().structure(PG, structure.clone()), structure);
    }

    #[test]
    fn hidden_names_compare_without_case() {
        let hidden = hidden();
        assert!(hidden.hides_table("PUBLIC", "Secrets"));
        assert!(hidden.hides_column("public", "People", "SSN"));
        assert!(hidden.hides_column("public", "secrets", "anything"));
        assert!(!hidden.hides_column("public", "people", "name"));
        assert!(!hidden.hides_column("other", "people", "ssn"));
    }

    #[test]
    fn normalizing_trims_drops_blanks_and_repeats_and_columns_of_hidden_tables() {
        let messy = HiddenObjects {
            tables: vec![
                HiddenTable {
                    schema: " public ".into(),
                    table: "secrets".into(),
                },
                HiddenTable {
                    schema: "public".into(),
                    table: "secrets".into(),
                },
                HiddenTable {
                    schema: "public".into(),
                    table: " ".into(),
                },
            ],
            columns: vec![
                HiddenColumn {
                    schema: "public".into(),
                    table: "secrets".into(),
                    column: "value".into(),
                },
                HiddenColumn {
                    schema: "public".into(),
                    table: "people".into(),
                    column: "ssn ".into(),
                },
            ],
        };
        assert_eq!(messy.normalized(), hidden());
    }
}
