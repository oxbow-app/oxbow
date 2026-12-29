//! What each shared connection lets agents do, and the refusals that tell the agent what the user can turn on.

use serde_json::Value;

use crate::domain::{ConnectionConfig, EngineKind};
use crate::mcp::access::ConnectionAccess;
use crate::mcp::hidden::HiddenObjects;
use crate::mcp::hidden_query::{StatementUse, check_statement};
use crate::sql::{StatementKind, classify_statement};

use super::McpService;
use super::arguments::required_str;
use super::outcome::{CallLog, Refusal};

/// Lets `sql` through only when it is exactly one read statement.
pub(super) fn ensure_read(engine: EngineKind, sql: &str) -> Result<(), Refusal> {
    match classify_statement(engine, sql) {
        Ok(StatementKind::Read) => Ok(()),
        Ok(_) => Err(Refusal::blocked(
            "Blocked: this connection is read only for agents. Send a single read statement \
             (SELECT, WITH, VALUES, TABLE, SHOW, EXPLAIN, DESCRIBE).",
        )),
        Err(rejection) => Err(Refusal::blocked(format!(
            "Blocked: {rejection}. Only single read statements run here."
        ))),
    }
}

/// Where in Oxbow the user shares a connection, for the refusals that ask the agent to send them there.
pub(super) const WHERE_TO_SHARE: &str =
    "Settings, Agents tab, or the Agent Activity tab of a window connected to it";

/// What a tool needs a shared connection to allow.
#[derive(Debug, Clone, Copy)]
pub(super) enum Needs {
    Schema,
    Reads,
    Writes,
    Proposals,
    Editor,
}

impl Needs {
    pub(super) fn allowed_by(self, access: &ConnectionAccess) -> bool {
        match self {
            Self::Schema => access.schema,
            Self::Reads => access.queries.allows_reads(),
            Self::Writes => access.queries.allows_writes(),
            Self::Proposals => access.changes.allows_proposals(),
            Self::Editor => access.editor,
        }
    }

    /// What a protected connection refuses whatever its sharing says, in case `mcp.json` was edited by hand.
    pub(super) fn never_when_protected(self) -> bool {
        matches!(self, Self::Writes | Self::Editor)
    }

    /// Why `connection` refuses the call, and the setting the user would change to allow it. A write on a
    /// connection that takes proposals points to `propose_changes`, which needs no change from the user. On a
    /// protected connection writes are never allowed, so the refusal names no setting for them.
    pub(super) fn refusal(
        self,
        connection: &str,
        access: &ConnectionAccess,
        protected: bool,
    ) -> String {
        let proposals = access.changes.allows_proposals();
        if matches!(self, Self::Writes) && protected {
            let instead = if proposals {
                " Use propose_changes: the user reviews the changes in Oxbow before they are saved."
            } else {
                ""
            };
            return format!(
                "Blocked: `{connection}` is protected in Oxbow, where agents never change rows directly.{instead}"
            );
        }
        if matches!(self, Self::Editor) && protected {
            return format!(
                "Blocked: `{connection}` is protected in Oxbow, where agents cannot open SQL in the editor: it \
                 would run with the connection's own user."
            );
        }
        let (what, setting) = match self {
            Self::Schema => ("see its schema", "turn on Schema"),
            Self::Reads => ("run queries", "set Queries to Read Only"),
            Self::Writes => ("change rows", "set Queries to Read & Write"),
            Self::Proposals => ("propose changes", "set Changes to Review in Oxbow"),
            Self::Editor => ("open SQL in the editor", "turn on Open in Editor"),
        };
        let refusal = format!(
            "Blocked: `{connection}` does not let agents {what}. To allow it, the user can {setting} for it \
             in Oxbow ({WHERE_TO_SHARE})."
        );
        if matches!(self, Self::Writes) && proposals {
            return format!(
                "{refusal} It does take proposed changes: propose_changes sends them to the user for review."
            );
        }
        refusal
    }
}

/// Refuses `sql` when its text reaches a table or column the connection hides (`hidden_query.rs`).
pub(super) fn ensure_not_hidden(
    hidden: &HiddenObjects,
    engine: EngineKind,
    sql: &str,
    statement_use: StatementUse,
) -> Result<(), Refusal> {
    check_statement(hidden, engine, sql, statement_use).map_err(|reason| {
        Refusal::blocked(format!(
            "Blocked: {reason}. The user chooses what agents see in Oxbow's Settings, Agents tab."
        ))
    })
}

impl McpService {
    /// The saved connection named by the `connection` argument (id or name), if it shares what `allowed` asks.
    pub(super) fn shared_connection(
        &self,
        arguments: &Value,
        log: &mut CallLog,
        needs: Needs,
    ) -> Result<ConnectionConfig, Refusal> {
        let wanted = required_str(arguments, "connection")?;
        let settings = self.access.settings();
        let config = self
            .saved_connections()?
            .into_iter()
            .filter(|config| settings.access(&config.id).is_shared())
            .find(|config| config.id == wanted || config.name == wanted)
            .ok_or_else(|| {
                Refusal::blocked(format!(
                    "No shared connection `{wanted}`. Call list_connections for the ones you can use."
                ))
            })?;
        log.connection = Some((config.id.clone(), config.name.clone()));
        let access = settings.access(&config.id);
        let protected = settings.is_protected(&config.id);
        if !needs.allowed_by(&access) || (protected && needs.never_when_protected()) {
            return Err(Refusal::blocked(needs.refusal(
                &config.name,
                &access,
                protected,
            )));
        }
        Ok(config)
    }

    /// What `connection_id` hides from agents, read on every call like the sharing.
    pub(super) fn hidden(&self, connection_id: &str) -> HiddenObjects {
        self.access.settings().hidden(connection_id)
    }

    pub(super) fn saved_connections(&self) -> Result<Vec<ConnectionConfig>, Refusal> {
        self.connections
            .list()
            .map_err(|error| Refusal::error(error.to_string()))
    }
}
