//! The tools that change something or hand it to the user: row changes, proposals for review and SQL left in the
//! editor.

use std::sync::atomic::Ordering;

use serde_json::Value;

use crate::domain::{ConnectionConfig, TableKind};
use crate::edits::{PendingChange, TableRef};
use crate::mcp::activity::ActivityResult;
use crate::mcp::hidden_query::StatementUse;
use crate::mcp::open_query::{QueryDraft, summarize, tab_title};
use crate::mcp::propose_changes::{
    ChangeProposal, is_required, key_filter, parse_changes, summary,
};
use crate::mcp::write_statement::run_row_change;
use crate::sessions::SessionError;
use crate::sql::classify_row_change;

use super::McpService;
use super::arguments::{optional_str, required_str};
use super::outcome::{CallLog, Refusal};
use super::permissions::{Needs, ensure_not_hidden};

/// The database the window must be on to show what an agent sent. A SQLite connection is its file: the path
/// in `database` is never the name a session reports, and there is no other database to be on.
pub(super) fn window_database(config: &ConnectionConfig) -> Option<String> {
    if config.engine.database_is_file() {
        return None;
    }
    config.database.clone()
}

impl McpService {
    /// Checks the agent's changes against the table and hands them to the window as pending edits. Nothing
    /// runs: the user saves or discards them in Oxbow, and the call returns without waiting for that.
    pub(super) async fn propose_changes(
        &self,
        client: Option<&str>,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Proposals)?;
        let Some(listener) = &self.proposals else {
            return Err(Refusal::error(
                "Oxbow cannot show proposals right now; nothing was sent.",
            ));
        };
        let structure = self.unfiltered_structure(&config, arguments).await?;
        let hidden = self.hidden(&config.id);
        // An insert cannot give a column the agent does not see; one that needs a value would only fail on Save.
        let inserts_fail = structure.columns.iter().any(|column| {
            is_required(column)
                && hidden.hides_column(&structure.schema, &structure.name, &column.name)
        });
        let structure = hidden.structure(config.engine, structure);
        if structure.kind != TableKind::Table {
            return Err(Refusal::blocked(format!(
                "`{}.{}` is a view; propose changes to a table.",
                structure.schema, structure.name
            )));
        }
        let changes = parse_changes(&structure, arguments.get("changes"))
            .map_err(|reason| Refusal::blocked(format!("Not sent: {reason}")))?;
        let inserts = changes
            .iter()
            .any(|change| matches!(change, PendingChange::Insert { .. }));
        if inserts_fail && inserts {
            return Err(Refusal::blocked(format!(
                "Not sent: inserts into `{}` cannot be proposed here, because the table needs a value this \
                 connection does not let you give. Propose only updates and deletes.",
                structure.name
            )));
        }
        let count = changes.len();
        let what = summary(&changes);
        let id = self.next_proposal.fetch_add(1, Ordering::Relaxed);
        let proposal = ChangeProposal {
            id: format!("{}-{id}", jiff::Timestamp::now().as_millisecond()),
            client: client.map(str::to_owned),
            connection_id: config.id.clone(),
            connection_name: config.name.clone(),
            database: window_database(&config),
            table: TableRef {
                schema: Some(structure.schema.clone()),
                table: structure.name.clone(),
            },
            filter: key_filter(config.engine, &changes),
            changes,
        };
        listener(&proposal);
        let qualified = format!("{}.{}", structure.schema, structure.name);
        log.rows = Some(count as u64);
        log.outcome = Some((
            ActivityResult::Review,
            format!("Sent for review: {what} on {qualified}"),
        ));
        let noun = if count == 1 { "change" } else { "changes" };
        Ok(format!(
            "{count} {noun} sent to Oxbow for review ({what} on {qualified}). Nothing was written: the user \
             reviews them in Oxbow and saves or discards them there. Do not assume they were applied; check \
             later with run_query if needed.{}",
            self.waiting_note(&config.id, "they wait", "them")
        ))
    }

    /// Checks the agent's SQL and hands it to the window, which opens it in a new editor tab. Nothing runs:
    /// the user reads it and runs it, and the call returns without waiting for that.
    pub(super) fn open_query(
        &self,
        client: Option<&str>,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Editor)?;
        let Some(listener) = &self.drafts else {
            return Err(Refusal::error(
                "Oxbow cannot open SQL right now; nothing was sent.",
            ));
        };
        let sql = required_str(arguments, "sql")?;
        log.sql = Some(sql.to_owned());
        let summary = summarize(config.engine, &self.hidden(&config.id), sql).map_err(|reason| {
            Refusal::blocked(format!(
                "Not opened: {reason}. The user chooses what agents see in Oxbow's Settings, Agents tab."
            ))
        })?;
        let id = self.next_proposal.fetch_add(1, Ordering::Relaxed);
        listener(&QueryDraft {
            id: format!("{}-{id}", jiff::Timestamp::now().as_millisecond()),
            client: client.map(str::to_owned),
            connection_id: config.id.clone(),
            connection_name: config.name.clone(),
            database: window_database(&config),
            title: tab_title(optional_str(arguments, "title")),
            sql: sql.to_owned(),
            summary,
        });
        let what = summary.describe();
        log.outcome = Some((
            ActivityResult::Review,
            format!("Opened in the editor: {what}"),
        ));
        Ok(format!(
            "Opened in a new editor tab in Oxbow on {} ({what}). Nothing ran: the user reads the SQL and \
             runs it themselves if they want. Do not assume it ran; check later with run_query if needed.{}",
            config.name,
            self.waiting_note(&config.id, "it waits", "it")
        ))
    }

    /// What the agent should know when no window has `connection_id` open: what it sent waits for one, and
    /// is lost if Oxbow quits first. Empty when a window has it open.
    pub(super) fn waiting_note(&self, connection_id: &str, waits: &str, it: &str) -> String {
        if self.pool.is_open_in_window(connection_id) {
            return String::new();
        }
        format!(
            " No Oxbow window has this connection open now, so {waits} until the user connects to it; if \
             Oxbow quits first, {it} is lost."
        )
    }

    pub(super) async fn execute_statement(
        &self,
        request_key: &str,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Writes)?;
        let sql = required_str(arguments, "sql")?.to_owned();
        log.sql = Some(sql.clone());
        if let Err(rejection) = classify_row_change(config.engine, &sql) {
            return Err(Refusal::blocked(format!(
                "Blocked: {rejection}. execute_statement runs exactly one INSERT, UPDATE or DELETE, without \
                 RETURNING; schema changes, SET, LOCK, CALL, COPY and transaction control never run here."
            )));
        }
        ensure_not_hidden(
            &self.hidden(&config.id),
            config.engine,
            &sql,
            StatementUse::Write,
        )?;

        let write = self.with_session(&config.id, |session_id| {
            let sql = sql.clone();
            let timeout = self.query_timeout;
            async move {
                let exclusive = self.pool.exclusive(&session_id).await?;
                run_row_change(&*exclusive.session, &sql, timeout)
                    .await
                    .map_err(SessionError::from)
            }
        });
        let affected = self
            .cancellable(request_key, &config.id, write)
            .await
            .map_err(|refusal| self.unwritten(&config.id, refusal))?;
        log.rows = Some(affected);
        let rows = if affected == 1 { "row" } else { "rows" };
        Ok(format!("{affected} {rows} affected. Committed."))
    }

    /// A row change that failed, said so the model knows nothing was written, with the grants a separate MCP
    /// user needs when the database refused it for lack of them.
    pub(super) fn unwritten(&self, connection_id: &str, refusal: Refusal) -> Refusal {
        let mut message = format!("Not written, rolled back: {}", refusal.message);
        if let Some(user) = self.access.settings().user(connection_id)
            && refusal.message.contains("denied")
        {
            message.push_str(&format!(
                " Oxbow logs in to this connection as `{}` for agents; that user needs INSERT, UPDATE and \
                 DELETE grants for writes.",
                user.user
            ));
        }
        Refusal {
            result: refusal.result,
            message,
        }
    }
}
