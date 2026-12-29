//! What the parser learns about one statement: the names it uses and where each one may come from. Checking
//! them against the catalog is `resolve`'s job.

/// Where a query takes rows from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Source {
    /// A name that may be a table or view of the catalog.
    Table {
        schema: Option<String>,
        table: String,
        alias: Option<String>,
    },
    /// A subquery, a CTE, a function or anything else whose columns come from the query itself. `columns` is
    /// `None` when they cannot be known for sure.
    Derived {
        name: Option<String>,
        columns: Option<Vec<String>>,
    },
}

impl Source {
    /// The name the query refers to this source by: its alias, else its own name.
    pub(super) fn reference_name(&self) -> Option<&str> {
        match self {
            Source::Table { alias, table, .. } => Some(alias.as_deref().unwrap_or(table)),
            Source::Derived { name, .. } => name.as_deref(),
        }
    }
}

/// The names one `SELECT` (or `UPDATE`, `DELETE`...) can see. A subquery's scope has the enclosing one as
/// parent, so outer columns resolve there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Scope {
    pub(super) parent: Option<usize>,
    pub(super) sources: Vec<Source>,
    /// The select list's output names, which `ORDER BY` (and some engines elsewhere) may use.
    pub(super) outputs: Vec<String>,
    /// False when part of the `FROM` was not understood: a name may come from there, so none is reported.
    pub(super) complete: bool,
}

/// A table name to look for in the catalog; offsets are bytes into the script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TableFact {
    /// The schema and where it is written.
    pub(super) schema: Option<(String, usize, usize)>,
    pub(super) table: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// A column reference: `name`, `qualifier.name` or `schema.table.name`. `name` is `*` for `t.*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ColumnFact {
    pub(super) qualifier: Vec<String>,
    /// Where the qualifier ends, for marking it alone when it names nothing.
    pub(super) qualifier_end: usize,
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) scope: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Facts {
    pub(super) scopes: Vec<Scope>,
    pub(super) tables: Vec<TableFact>,
    pub(super) columns: Vec<ColumnFact>,
}

impl Facts {
    /// Opens a new scope under `parent` and returns its index.
    pub(super) fn open_scope(&mut self, parent: Option<usize>) -> usize {
        self.scopes.push(Scope {
            parent,
            complete: true,
            ..Scope::default()
        });
        self.scopes.len() - 1
    }

    /// `scope` and its ancestors, innermost first.
    pub(super) fn chain(&self, scope: usize) -> Vec<&Scope> {
        let mut chain = Vec::new();
        let mut next = Some(scope);
        while let Some(index) = next {
            let Some(found) = self.scopes.get(index) else {
                break;
            };
            chain.push(found);
            next = found.parent;
        }
        chain
    }
}
