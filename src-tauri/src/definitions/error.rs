use serde::Serialize;

use crate::domain::DriverError;
use crate::sessions::SessionError;

/// Why Oxbow refused a new definition before sending anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum DefinitionRefusal {
    /// The engine has no objects of that kind to edit (SQLite routines), or Oxbow does not edit that kind
    /// (sequences, types, events).
    #[error("objects of this kind cannot be edited on this engine")]
    NotEditable,
    /// The script has no statement.
    #[error("the definition is empty")]
    Empty,
    /// The first statement does not create the object the tab is tied to (another kind or another name).
    #[error("the definition creates another object")]
    OtherObject,
}

/// Where the object stands after a new definition failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DefinitionOutcome {
    /// Nothing changed: the engine rolled the change back, or it failed before the object was dropped.
    Unchanged,
    /// The engine could not replace the object atomically (MySQL), so its old definition was created again.
    Restored,
    /// The old definition could not be created again either: the object no longer exists.
    Dropped,
    /// The object was created with its new definition, and a statement after its `CREATE` failed (MySQL).
    Partial,
}

/// Why a new definition was not applied.
#[derive(Debug, thiserror::Error)]
pub enum DefinitionError {
    #[error(transparent)]
    Refused(#[from] DefinitionRefusal),
    /// The connection is read only; nothing was sent.
    #[error("the connection is read only")]
    ReadOnly,
    #[error(transparent)]
    Session(#[from] SessionError),
    /// Reading the current definition, or `BEGIN` / `COMMIT`, failed.
    #[error(transparent)]
    Driver(#[from] DriverError),
    /// The server rejected a statement of the new definition. `line` is the script's line the server
    /// pointed at (1-based), when it did.
    #[error("the definition failed: {source}")]
    Failed {
        line: Option<u32>,
        outcome: DefinitionOutcome,
        #[source]
        source: DriverError,
    },
}
