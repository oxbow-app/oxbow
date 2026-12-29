use serde::{Deserialize, Serialize};

use crate::domain::TableKind;

/// One tab that was open in a connection's workspace, in a form that survives a restart: a query tab is
/// its saved query or the `.sql` file it is tied to, a table tab is the table it browses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OpenTab {
    Query {
        query_id: String,
    },
    Table {
        schema: Option<String>,
        table: String,
        /// Table or view, for the tab's icon; files written before it was saved read as a table.
        #[serde(default)]
        table_kind: TableKind,
    },
    /// The diagram of one schema.
    Diagram {
        schema: String,
    },
    /// A `.sql` file opened from disk, by its path; it is read again when the tab reopens.
    File {
        path: String,
    },
}

/// The tabs to reopen the next time a connection is opened, in tab-bar order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenTabs {
    pub tabs: Vec<OpenTab>,
    /// Position in `tabs` of the selected tab; `None` when no tab is selected.
    pub active: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_tab_saved_without_its_kind_reads_as_a_table() {
        let saved = r#"{"tabs":[{"kind":"table","schema":null,"table":"t"}],"active":0}"#;

        let tabs: OpenTabs = serde_json::from_str(saved).unwrap();

        assert_eq!(
            tabs.tabs,
            vec![OpenTab::Table {
                schema: None,
                table: "t".into(),
                table_kind: TableKind::Table,
            }]
        );
    }
}
