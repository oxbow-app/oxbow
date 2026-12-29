//! Import Connections. Both commands touch files or the Keychain, so they run on a blocking thread.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager, Runtime, State};

use crate::commands::CommandError;
use crate::connections::import::{
    ImportOutcome, ImportScans, ScanReport, SourceLocations, import, scan_all,
};
use crate::state::AppState;

/// Looks for connections in every source and keeps what it found (secrets included) for
/// `import_connections`. Connections Oxbow already has are marked.
#[tauri::command]
pub async fn scan_connection_imports<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    scans: State<'_, ImportScans>,
) -> Result<ScanReport, CommandError> {
    let existing = state.connection_service().list_connections()?;
    let locations = locations(&app);
    let report = tokio::task::spawn_blocking(move || scan_all(&locations, &existing))
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
    scans.replace(report.connections.clone());
    Ok(report)
}

/// Saves the connections of the last scan whose keys are `keys`, in a group per source, and forgets the scan.
#[tauri::command]
pub async fn import_connections(
    state: State<'_, AppState>,
    scans: State<'_, ImportScans>,
    keys: Vec<String>,
) -> Result<ImportOutcome, CommandError> {
    let found = scans.take(&keys);
    Ok(state
        .with_connection_service(move |service| import(service, found, new_id))
        .await?)
}

/// The system's folders for this user, and the environment that overrides them. A folder the system cannot
/// name is left empty, so the sources under it are simply not found.
fn locations<R: Runtime>(app: &AppHandle<R>) -> SourceLocations {
    let path = app.path();
    let env = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    SourceLocations {
        home: path.home_dir().unwrap_or_default(),
        data_dir: path.data_dir().unwrap_or_default(),
        config_dir: path.config_dir().unwrap_or_default(),
        pgpass_file: env("PGPASSFILE").map(Into::into),
        login_name: env("USER")
            .or_else(|| env("USERNAME"))
            .map(|name| name.to_string_lossy().into_owned()),
    }
}

/// A random version 4 UUID, the shape of the ids the window gives new connections and groups. Without random
/// bytes (never seen in practice) the clock and a counter still keep the ids of one import apart.
fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut bytes = (nanos ^ (u128::from(count) << 64)).to_le_bytes();
    if let Err(error) = getrandom::fill(&mut bytes) {
        log::error!("no random bytes for a new connection id: {error}");
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}
