//! The endpoint the `oxbow-mcp` bridge connects to (`endpoint`: a Unix socket, or a named pipe on Windows).
//! Each connection is one MCP client speaking the stdio framing (one JSON-RPC message per line), forwarded
//! unchanged by the bridge.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc;

use super::endpoint;
use super::protocol::{self, Incoming};
use super::service::McpService;

/// How often idle MCP sessions are looked for.
const IDLE_SWEEP: Duration = Duration::from_secs(60);
/// The longest line a client may send; MCP requests from Oxbow's tools are small.
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Hears the names of the connected clients whenever one connects, introduces itself or leaves.
pub type ClientsListener = Arc<dyn Fn(Vec<String>) + Send + Sync>;

pub struct McpServer {
    service: Arc<McpService>,
    /// By connection number; `None` until the client says its name.
    clients: Mutex<BTreeMap<u64, Option<String>>>,
    next_client: AtomicU64,
    clients_listener: Option<ClientsListener>,
}

impl McpServer {
    pub fn new(service: Arc<McpService>) -> Self {
        Self {
            service,
            clients: Mutex::default(),
            next_client: AtomicU64::new(1),
            clients_listener: None,
        }
    }

    pub fn with_clients_listener(mut self, listener: ClientsListener) -> Self {
        self.clients_listener = Some(listener);
        self
    }

    pub fn service(&self) -> &McpService {
        &self.service
    }

    /// The names of the connected clients; one that has not introduced itself is "unknown client".
    pub fn clients(&self) -> Vec<String> {
        self.lock_clients()
            .values()
            .map(|name| name.clone().unwrap_or_else(|| "unknown client".to_owned()))
            .collect()
    }

    /// Listens on `address` (`endpoint::address`) until the app quits. One another running Oxbow answers on is
    /// left alone.
    pub async fn serve(self: Arc<Self>, address: PathBuf) {
        let mut listener = match endpoint::bind(&address).await {
            Ok(listener) => listener,
            Err(error) => {
                log::error!("the MCP server could not listen: {error}");
                return;
            }
        };
        let sweeper = Arc::clone(&self.service);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(IDLE_SWEEP).await;
                sweeper.close_idle_sessions().await;
            }
        });
        loop {
            match listener.accept().await {
                Ok(stream) => {
                    tokio::spawn(Arc::clone(&self).handle(stream));
                }
                Err(error) => log::warn!("the MCP server could not accept a connection: {error}"),
            }
        }
    }

    async fn handle<S>(self: Arc<Self>, stream: S)
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let number = self.next_client.fetch_add(1, Ordering::Relaxed);
        self.lock_clients().insert(number, None);
        self.clients_changed();

        let (read, mut write) = tokio::io::split(stream);
        let (out, mut outgoing) = mpsc::unbounded_channel::<String>();
        let writer = tokio::spawn(async move {
            while let Some(mut line) = outgoing.recv().await {
                line.push('\n');
                if write.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });

        let mut lines = BufReader::new(read).lines();
        loop {
            let line = match lines.next_line().await {
                Ok(Some(line)) => line,
                Ok(None) => break,
                Err(error) => {
                    log::warn!("an MCP client connection failed: {error}");
                    break;
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            if line.len() > MAX_LINE_BYTES {
                let _ = out.send(protocol::error(
                    &Value::Null,
                    protocol::INVALID_REQUEST,
                    "message too large",
                ));
                continue;
            }
            Arc::clone(&self).dispatch(number, &line, &out).await;
        }

        drop(out);
        // Lets the answers of calls still running go out before the socket closes; the calls end on their own.
        let _ = writer.await;
        self.lock_clients().remove(&number);
        self.clients_changed();
    }

    async fn dispatch(
        self: Arc<Self>,
        client: u64,
        line: &str,
        out: &mpsc::UnboundedSender<String>,
    ) {
        let (id, method, params) = match protocol::parse(line) {
            Incoming::Request { id, method, params } => (id, method, params),
            Incoming::Notification { method, params } => {
                if method == "notifications/cancelled"
                    && let Some(request) = params.get("requestId")
                {
                    self.service.cancel(&request_key(client, request)).await;
                }
                return;
            }
            Incoming::Response => return,
            Incoming::Invalid { id, code, message } => {
                let _ = out.send(protocol::error(&id, code, &message));
                return;
            }
        };
        let era = match protocol::era(&params) {
            Ok(era) => era,
            Err(requested) => {
                let _ = out.send(protocol::unsupported_version(&id, &requested));
                return;
            }
        };
        if let Some(name) = protocol::client_name(&params) {
            self.name_client(client, name);
        }
        let answer = match method.as_str() {
            "initialize" => protocol::result(&id, protocol::initialize_result(&params)),
            "server/discover" => protocol::result(&id, protocol::discover_result()),
            "ping" => protocol::result(&id, protocol::complete(json!({}), era)),
            "tools/list" => protocol::result(
                &id,
                protocol::tools_list_result(json!(self.service.tools()), era),
            ),
            "tools/call" => {
                // Runs on its own so a cancel or another call can be read meanwhile.
                let out = out.clone();
                tokio::spawn(async move {
                    let answer = self.call_tool(client, &id, &params, era).await;
                    let _ = out.send(answer);
                });
                return;
            }
            _ => protocol::error(
                &id,
                protocol::METHOD_NOT_FOUND,
                &format!("unknown method {method}"),
            ),
        };
        let _ = out.send(answer);
    }

    async fn call_tool(
        &self,
        client: u64,
        id: &Value,
        params: &Value,
        era: protocol::Era,
    ) -> String {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return protocol::error(id, protocol::INVALID_PARAMS, "tools/call needs a tool name");
        };
        let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
        let client_name = self.lock_clients().get(&client).cloned().flatten();
        let outcome = self
            .service
            .call(
                client_name.as_deref(),
                &request_key(client, id),
                name,
                &arguments,
            )
            .await;
        protocol::result(
            id,
            protocol::complete(protocol::tool_result(&outcome.text, outcome.is_error), era),
        )
    }

    fn name_client(&self, client: u64, name: String) {
        let changed = {
            let mut clients = self.lock_clients();
            match clients.get_mut(&client) {
                Some(slot) if slot.as_deref() != Some(name.as_str()) => {
                    *slot = Some(name);
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.clients_changed();
        }
    }

    fn clients_changed(&self) {
        if let Some(listener) = &self.clients_listener {
            listener(self.clients());
        }
    }

    /// The map is plain data, so a poisoned lock still holds valid values.
    fn lock_clients(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Option<String>>> {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Request ids are only unique per client.
fn request_key(client: u64, id: &Value) -> String {
    format!("{client}:{id}")
}
