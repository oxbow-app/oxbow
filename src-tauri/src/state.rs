use std::sync::Arc;

use crate::connections::ConnectionService;
use crate::connections::ConnectionStore;
use crate::drivers::DriverRegistry;
use crate::history::HistoryService;
use crate::import::RunningImports;
use crate::saved_queries::SavedQueryStore;
use crate::secrets::SecretStore;
use crate::sessions::{ConnectionListener, SessionServices, TransactionListener};
use crate::tunnel::KnownHosts;

/// Who hears what happens to the sessions: their connections and their transactions.
pub struct SessionListeners {
    pub connection: ConnectionListener,
    pub transaction: TransactionListener,
}

/// Everything the commands share, managed by Tauri (`app.manage`) and built once in `setup`.
pub struct AppState {
    connections: Arc<ConnectionStore>,
    secrets: Arc<dyn SecretStore>,
    pub sessions: SessionServices,
    pub history: HistoryService,
    pub saved_queries: SavedQueryStore,
    /// The SSH host keys Oxbow trusts, shared with the session service that checks them.
    pub known_hosts: Arc<KnownHosts>,
    /// The imports running, so Stop can reach them between statements.
    pub imports: RunningImports,
}

impl AppState {
    pub fn new(
        registry: DriverRegistry,
        connections: ConnectionStore,
        secrets: Arc<dyn SecretStore>,
        history: HistoryService,
        saved_queries: SavedQueryStore,
        known_hosts: KnownHosts,
        listeners: SessionListeners,
    ) -> Self {
        let known_hosts = Arc::new(known_hosts);
        let connections = Arc::new(connections);
        let sessions = SessionServices::builder(
            Arc::new(registry),
            Arc::clone(&connections),
            Arc::clone(&secrets),
        )
        .with_connection_listener(listeners.connection)
        .with_transaction_listener(listeners.transaction)
        .with_known_hosts(Arc::clone(&known_hosts))
        .build();
        Self {
            connections,
            secrets,
            sessions,
            history,
            saved_queries,
            known_hosts,
            imports: RunningImports::default(),
        }
    }

    /// The saved connections, for services outside the commands (the MCP server).
    pub fn connections(&self) -> &Arc<ConnectionStore> {
        &self.connections
    }

    /// The secret store, for services outside the commands (the MCP server's own users).
    pub fn secrets(&self) -> &Arc<dyn SecretStore> {
        &self.secrets
    }

    pub fn connection_service(&self) -> ConnectionService<'_> {
        ConnectionService::new(&self.connections, &*self.secrets)
    }

    /// Runs `op` with the connection service on a blocking thread, for anything that touches the Keychain: it
    /// may show a dialog and wait for the user, and a runtime worker stuck there also stalls the tasks queued
    /// on it (other tabs, the MCP server).
    pub async fn with_connection_service<T: Send + 'static>(
        &self,
        op: impl FnOnce(&ConnectionService<'_>) -> T + Send + 'static,
    ) -> T {
        let (connections, secrets) = (Arc::clone(&self.connections), Arc::clone(&self.secrets));
        tokio::task::spawn_blocking(move || op(&ConnectionService::new(&connections, &*secrets)))
            .await
            .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }
}
