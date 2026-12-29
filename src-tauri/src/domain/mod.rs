//! Engine-neutral types shared by drivers, services and the IPC layer.
//! Nothing here depends on a driver crate.

mod backup;
mod cell;
mod column;
mod connection;
mod diagram;
mod error;
mod login;
mod query;
mod schema;
mod schema_objects;
mod statement_failure;
mod structure;
mod table_view;

pub use backup::{BackupPlan, BackupScope, BackupStatement, BackupTable, NotExported};
pub use cell::Cell;
pub use column::{ColumnMeta, ColumnSource};
pub use connection::{
    ClientCertificate, ConnectionConfig, EngineKind, SshAuth, SshTunnelConfig, TlsMode,
};
pub use diagram::{DiagramLayout, DiagramTable, SchemaDiagram, TablePosition};
pub use error::{DriverError, UnreachableReason};
pub use login::LoginPrivileges;
pub use query::{MAX_SERVER_MESSAGES, QuerySummary, Row, ServerMessage};
pub use schema::{DatabaseInfo, SchemaNode, SchemaTree, TableKind, TableNode};
pub use schema_objects::{
    EnumTypeInfo, EventInfo, RoutineInfo, RoutineKind, SchemaObjectKind, SchemaObjectRef,
    SchemaObjects, SequenceInfo,
};
pub use statement_failure::{StatementFailure, line_of_byte, line_of_char};
pub use structure::{
    CheckConstraint, ColumnIdentity, ForeignKey, GeneratedColumn, PrimaryKey, ReferentialAction,
    StructureColumn, TableIndex, TableStructure, TableTrigger, TriggerEvent, TriggerTiming,
    UniqueConstraint,
};
pub use table_view::{SortDirection, SortKey, TableView};
