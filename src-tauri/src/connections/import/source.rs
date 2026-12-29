use serde::Serialize;

/// Where Import Connections looks for connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportSource {
    TablePlus,
    #[serde(rename = "dbeaver")]
    DBeaver,
    DataGrip,
    /// PostgreSQL's password file, `~/.pgpass`.
    #[serde(rename = "pgpass")]
    PgPass,
    /// MySQL's option file, `~/.my.cnf`.
    MyCnf,
}

impl ImportSource {
    /// Every source, in the order the window lists them.
    pub const ALL: [Self; 5] = [
        Self::TablePlus,
        Self::DBeaver,
        Self::DataGrip,
        Self::PgPass,
        Self::MyCnf,
    ];

    /// The name of the group the imported connections go to.
    pub fn group_name(self) -> &'static str {
        match self {
            Self::TablePlus => "TablePlus",
            Self::DBeaver => "DBeaver",
            Self::DataGrip => "DataGrip",
            Self::PgPass => "pgpass",
            Self::MyCnf => "MySQL Options",
        }
    }
}

/// What a scan found in one source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceReport {
    pub source: ImportSource,
    /// Whether the source's files are on this computer at all.
    pub present: bool,
    pub notes: Vec<SourceNote>,
}

impl SourceReport {
    pub fn absent(source: ImportSource) -> Self {
        Self {
            source,
            present: false,
            notes: Vec::new(),
        }
    }

    pub fn present(source: ImportSource) -> Self {
        Self {
            source,
            present: true,
            notes: Vec::new(),
        }
    }

    /// Adds `note` once.
    pub fn note(&mut self, note: SourceNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}

/// Something the window says about a source besides its connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SourceNote {
    /// Its passwords are in another app's keychain entry or an encrypted file: the connections come without
    /// them.
    PasswordsUnreadable,
    /// A file of the source could not be read or has a shape Oxbow does not know; `file` is its name.
    Unreadable { file: String },
    /// Connections to engines Oxbow does not support yet were left out.
    UnsupportedEngines { count: usize },
}

/// Everything one source gave: its report and its connections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceScan {
    pub report: SourceReport,
    pub found: Vec<super::FoundConnection>,
}

impl SourceScan {
    pub fn absent(source: ImportSource) -> Self {
        Self {
            report: SourceReport::absent(source),
            found: Vec::new(),
        }
    }
}
