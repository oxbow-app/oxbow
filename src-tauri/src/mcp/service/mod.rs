//! The tools agents call, independent of the transport: permissions, the MCP's own sessions, limits and the
//! activity log. The socket server in `server.rs` only moves JSON-RPC messages to and from here.

mod arguments;
mod definitions;
mod outcome;
mod permissions;
mod read_tools;
mod sessions;
#[cfg(test)]
mod tests;
mod users;
mod write_tools;

pub use outcome::ToolOutcome;
pub use users::CreateUserError;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::Mutex;

use crate::connections::ConnectionStore;
use crate::mcp::access::AccessStore;
use crate::mcp::activity::{ActivityEntry, ActivityLog, ActivityResult};
use crate::mcp::calls::{CallEvent, CallListener, CallStarted};
use crate::mcp::open_query::{self, QueryDraftListener};
use crate::mcp::propose_changes::ProposalListener;
use crate::secrets::SecretStore;
use crate::sessions::{CatalogReader, Login, SessionPool};

use self::definitions::{
    execute_statement_definition, propose_changes_definition, tool_definitions,
};
use self::outcome::{CallLog, Refusal};

/// The longest a `run_query` or an `execute_statement` may run on the server.
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// Tool calls allowed per minute, over all clients.
const CALLS_PER_MINUTE: usize = 60;

struct McpSession {
    session_id: String,
    /// The separate MCP user it logged in as, or `None` for the connection's own user.
    login: Option<Login>,
    last_used: Instant,
}

pub struct McpService {
    pool: Arc<SessionPool>,
    catalog: Arc<CatalogReader>,
    connections: Arc<ConnectionStore>,
    access: Arc<AccessStore>,
    /// Where the separate MCP users' passwords go; the sessions read them through `SessionConnector`.
    secrets: Arc<dyn SecretStore>,
    activity: Arc<ActivityLog>,
    /// The MCP's own session per connection id, never the user's tabs: an agent must not change the user's
    /// database, time zone or transaction, nor wait behind their query.
    open: Mutex<HashMap<String, McpSession>>,
    /// Running `run_query`, `explain_query` and `execute_statement` calls by request key, so a client's cancel reaches the server.
    running: std::sync::Mutex<HashMap<String, String>>,
    recent_calls: std::sync::Mutex<Vec<Instant>>,
    query_timeout: Duration,
    /// Where `propose_changes` sends its proposals (the window); without one, proposals are refused.
    proposals: Option<ProposalListener>,
    /// Where `open_query` sends its SQL (the window); without one, it is refused.
    drafts: Option<QueryDraftListener>,
    /// Numbers proposals and drafts.
    next_proposal: AtomicU64,
    /// Hears every call start and end (the window's live indicator), if anyone listens.
    calls: Option<CallListener>,
}

impl McpService {
    pub fn new(
        pool: Arc<SessionPool>,
        catalog: Arc<CatalogReader>,
        connections: Arc<ConnectionStore>,
        access: Arc<AccessStore>,
        secrets: Arc<dyn SecretStore>,
        activity: Arc<ActivityLog>,
    ) -> Self {
        Self {
            pool,
            catalog,
            connections,
            access,
            secrets,
            activity,
            open: Mutex::default(),
            running: std::sync::Mutex::default(),
            recent_calls: std::sync::Mutex::default(),
            query_timeout: QUERY_TIMEOUT,
            proposals: None,
            drafts: None,
            next_proposal: AtomicU64::new(1),
            calls: None,
        }
    }

    /// Replaces the 30 second limit on an agent read (the integration tests use a short one).
    pub fn with_query_timeout(mut self, timeout: Duration) -> Self {
        self.query_timeout = timeout;
        self
    }

    /// Sends what `propose_changes` accepts to `listener` (the window, as a Tauri event).
    pub fn with_proposal_listener(mut self, listener: ProposalListener) -> Self {
        self.proposals = Some(listener);
        self
    }

    /// Sends what `open_query` accepts to `listener` (the window, as a Tauri event).
    pub fn with_draft_listener(mut self, listener: QueryDraftListener) -> Self {
        self.drafts = Some(listener);
        self
    }

    /// Tells `listener` when each call starts and ends (the window, as Tauri events).
    pub fn with_call_listener(mut self, listener: CallListener) -> Self {
        self.calls = Some(listener);
        self
    }

    pub fn access(&self) -> &AccessStore {
        &self.access
    }

    pub fn activity(&self) -> &ActivityLog {
        &self.activity
    }

    /// The tools, as `tools/list` returns them: always all of them, whatever the user shares. A call the
    /// sharing does not allow is refused with what the user has to turn on, so the agent can tell them; a
    /// missing tool would leave it guessing, and not every client fetches the list again when it changes.
    pub fn tools(&self) -> Value {
        let mut tools = tool_definitions();
        if let Some(list) = tools.as_array_mut() {
            list.push(execute_statement_definition());
            list.push(propose_changes_definition());
            list.push(open_query::definition());
        }
        tools
    }

    /// Runs tool `name`. `request_key` identifies the call for [`McpService::cancel`].
    pub async fn call(
        &self,
        client: Option<&str>,
        request_key: &str,
        name: &str,
        arguments: &Value,
    ) -> ToolOutcome {
        let started = Instant::now();
        let mut log = CallLog::default();
        self.tell_calls(|| {
            CallEvent::Started(CallStarted {
                key: request_key.to_owned(),
                client: client.map(str::to_owned),
                tool: name.to_owned(),
                connection: self.connection_label(arguments),
            })
        });
        let outcome = self
            .dispatch(client, request_key, name, arguments, &mut log)
            .await;
        self.tell_calls(|| CallEvent::Ended {
            key: request_key.to_owned(),
        });
        let (result, message) = match &outcome {
            Ok(_) => log
                .outcome
                .take()
                .map_or((ActivityResult::Done, None), |(result, message)| {
                    (result, Some(message))
                }),
            Err(refusal) => (refusal.result, Some(refusal.message.clone())),
        };
        let (connection_id, connection_name) = log.connection.unzip();
        self.activity.record(&ActivityEntry {
            at: jiff::Timestamp::now().to_string(),
            client: client.map(str::to_owned),
            tool: name.to_owned(),
            connection_id,
            connection_name,
            sql: log.sql,
            result,
            rows: log.rows,
            millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            message,
        });
        match outcome {
            Ok(text) => ToolOutcome::ok(text),
            Err(refusal) => ToolOutcome::error(refusal.message),
        }
    }

    /// Builds the event only when someone listens: naming the connection reads the saved connections.
    fn tell_calls(&self, event: impl FnOnce() -> CallEvent) {
        if let Some(listener) = &self.calls {
            listener(&event());
        }
    }

    /// The saved name of the connection the `connection` argument names (by id or name), or the argument as
    /// given when it names none.
    fn connection_label(&self, arguments: &Value) -> Option<String> {
        let wanted = arguments.get("connection")?.as_str()?;
        let saved = self.saved_connections().ok()?;
        Some(
            saved
                .into_iter()
                .find(|config| config.id == wanted || config.name == wanted)
                .map_or_else(|| wanted.to_owned(), |config| config.name),
        )
    }

    /// Stops the statement started by `request_key` on the server, if it still runs.
    pub async fn cancel(&self, request_key: &str) {
        let connection_id = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(request_key)
            .cloned();
        let Some(connection_id) = connection_id else {
            return;
        };
        let session_id = self
            .open
            .lock()
            .await
            .get(&connection_id)
            .map(|open| open.session_id.clone());
        if let Some(session_id) = session_id
            && let Err(error) = self.pool.cancel(&session_id).await
        {
            log::warn!("could not cancel an MCP query: {error}");
        }
    }

    async fn dispatch(
        &self,
        client: Option<&str>,
        request_key: &str,
        name: &str,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        if !self.access.settings().enabled {
            return Err(Refusal::blocked(
                "Blocked: agents are turned off in Oxbow, so no connection can be used. Ask the user to turn \
                 on Agents in Oxbow's Settings, Agents tab, or in the Agent Activity tab.",
            ));
        }
        self.take_rate_slot()?;
        match name {
            "list_connections" => self.list_connections(),
            "list_tables" => self.list_tables(arguments, log).await,
            "describe_table" => self.describe_table(arguments, log).await,
            "run_query" => self.run_query(request_key, arguments, log).await,
            "explain_query" => self.explain_query(request_key, arguments, log).await,
            "execute_statement" => self.execute_statement(request_key, arguments, log).await,
            "propose_changes" => self.propose_changes(client, arguments, log).await,
            "open_query" => self.open_query(client, arguments, log),
            _ => Err(Refusal::blocked(format!("Unknown tool `{name}`."))),
        }
    }

    fn take_rate_slot(&self) -> Result<(), Refusal> {
        let mut calls = self
            .recent_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        calls.retain(|at| at.elapsed() < Duration::from_secs(60));
        if calls.len() >= CALLS_PER_MINUTE {
            return Err(Refusal::blocked(format!(
                "Too many calls: Oxbow allows {CALLS_PER_MINUTE} per minute. Wait and try again."
            )));
        }
        calls.push(Instant::now());
        Ok(())
    }
}
