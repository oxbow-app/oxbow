//! The catalog the editor sent, indexed for lookups that ignore case: a name that differs only in case is
//! never reported, since engines and settings disagree on whether case matters.

use std::collections::{HashMap, HashSet};

use super::types::{Catalog, CatalogTable};

pub(super) struct CatalogIndex {
    /// Lowercase schema -> real schema and its tables (lowercase -> real name).
    schemas: HashMap<String, (String, HashMap<String, String>)>,
    /// Lowercase table -> every catalog table of that name.
    tables: HashMap<String, Vec<CatalogTable>>,
    /// Lowercase schema and table -> lowercase column names. `None` for a table sent without columns: a
    /// relation that seems to have none could not be read.
    columns: HashMap<(String, String), Option<HashSet<String>>>,
}

/// The columns of a table, as far as the catalog knows them.
pub(super) enum Columns<'a> {
    Known(&'a HashSet<String>),
    /// The editor has not loaded them yet; it may send them on the next check.
    NotLoaded(CatalogTable),
    Unknown,
}

impl CatalogIndex {
    pub(super) fn new(catalog: &Catalog) -> Self {
        let mut schemas = HashMap::new();
        let mut tables: HashMap<String, Vec<CatalogTable>> = HashMap::new();
        for (schema, names) in &catalog.schemas {
            let mut by_name = HashMap::new();
            for table in names {
                by_name.insert(table.to_lowercase(), table.clone());
                tables
                    .entry(table.to_lowercase())
                    .or_default()
                    .push(CatalogTable {
                        schema: schema.clone(),
                        table: table.clone(),
                    });
            }
            schemas.insert(schema.to_lowercase(), (schema.clone(), by_name));
        }
        let columns = catalog
            .columns
            .iter()
            .map(|table| {
                let key = (table.schema.to_lowercase(), table.table.to_lowercase());
                let names = (!table.columns.is_empty()).then(|| {
                    table
                        .columns
                        .iter()
                        .map(|column| column.to_lowercase())
                        .collect()
                });
                (key, names)
            })
            .collect();
        Self {
            schemas,
            tables,
            columns,
        }
    }

    pub(super) fn has_schema(&self, schema: &str) -> bool {
        self.schemas.contains_key(&schema.to_lowercase())
    }

    /// The catalog table `schema.table`, or the only table named `table` in any schema. `None` when there is
    /// none, or several and the query does not say which.
    pub(super) fn table(&self, schema: Option<&str>, table: &str) -> Option<CatalogTable> {
        let table = table.to_lowercase();
        if let Some(schema) = schema {
            let (real_schema, tables) = self.schemas.get(&schema.to_lowercase())?;
            return tables.get(&table).map(|real| CatalogTable {
                schema: real_schema.clone(),
                table: real.clone(),
            });
        }
        match self.tables.get(&table).map(Vec::as_slice) {
            Some([only]) => Some(only.clone()),
            _ => None,
        }
    }

    /// Whether any schema has a table named `table`.
    pub(super) fn has_table_anywhere(&self, table: &str) -> bool {
        self.tables.contains_key(&table.to_lowercase())
    }

    pub(super) fn columns(&self, table: CatalogTable) -> Columns<'_> {
        let key = (table.schema.to_lowercase(), table.table.to_lowercase());
        match self.columns.get(&key) {
            Some(Some(names)) => Columns::Known(names),
            Some(None) => Columns::Unknown,
            None => Columns::NotLoaded(table),
        }
    }
}
