//! Import Connections: reads the connections other database apps and client files on this computer know
//! (TablePlus, DBeaver, DataGrip, `~/.pgpass`, `~/.my.cnf`) and saves the ones the user picks as Oxbow
//! connections, one group per source.
//!
//! Each importer reads its source's files and never fails as a whole: a missing source is absent, a file it
//! cannot read is a note, a connection to an engine Oxbow does not support is counted and left out. The
//! passwords a source gives stay in the backend (the last scan) until the import saves them to the system's
//! credential store.

pub mod commands;
mod datagrip;
mod dbeaver;
mod dbeaver_credentials;
mod found;
mod jdbc_url;
mod locations;
mod my_cnf;
mod pgpass;
mod scan;
mod scans;
mod service;
mod source;
mod tableplus;
mod xml_records;

pub use found::{FoundConnection, PasswordState};
pub use locations::SourceLocations;
pub use scan::{ScanReport, scan_all};
pub use scans::ImportScans;
pub use service::{ImportOutcome, import};
pub use source::{ImportSource, SourceNote, SourceReport, SourceScan};
