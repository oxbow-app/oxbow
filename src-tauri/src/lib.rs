pub mod admin;
pub mod backup;
pub mod commands;
pub mod connections;
pub mod data_search;
pub mod ddl;
pub mod definitions;
pub mod diagram_export;
pub mod dialects;
pub mod domain;
pub mod drivers;
pub mod edits;
pub mod export;
#[cfg(target_os = "macos")]
pub mod full_screen;
pub mod history;
pub mod import;
pub mod mcp;
pub mod menu;
pub mod plan;
pub mod saved_queries;
pub mod secrets;
pub mod sessions;
pub mod settings_window;
pub mod sql;
pub mod sql_files;
pub mod state;
pub mod tunnel;
pub mod updates;

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use tauri::Manager;

use crate::connections::ConnectionStore;
use crate::drivers::DriverRegistry;
use crate::drivers::mysql::MySqlConnector;
use crate::drivers::postgres::PostgresConnector;
use crate::drivers::sqlite::SqliteConnector;
use crate::history::HistoryService;
use crate::saved_queries::SavedQueryStore;
use crate::secrets::SecretStore;
use crate::state::{AppState, SessionListeners};
use crate::tunnel::KnownHosts;
use crate::updates::{UpdatePreferencesStore, UpdateService};

/// Name of the saved connections file, inside the app config dir.
const CONNECTIONS_FILE: &str = "connections.json";
/// Name of the query history file (JSON lines), inside the app data dir.
const HISTORY_FILE: &str = "history.jsonl";
/// Name of the saved queries file, inside the app data dir.
const SAVED_QUERIES_FILE: &str = "saved-queries.json";
/// Name of the file that remembers the backups made (they are files of their own), inside the app data dir.
const BACKUPS_FILE: &str = "backups.json";
/// Name of the file with the SSH host keys trusted in Oxbow (OpenSSH known_hosts format), inside the app
/// data dir. `~/.ssh/known_hosts` is read too but never written.
const KNOWN_HOSTS_FILE: &str = "known_hosts";

/// A window whose page loads again (a reload) has lost the ids of the sessions it opened, which would stay
/// connected until the app quits: they are closed as it starts loading. On the first load there are none.
fn close_sessions_of_reloaded_window<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    payload: &tauri::webview::PageLoadPayload<'_>,
) {
    if payload.event() != tauri::webview::PageLoadEvent::Started {
        return;
    }
    let Some(state) = webview.try_state::<AppState>() else {
        return;
    };
    // Picked now, before the page can open new ones.
    let stale = state.sessions.pool.owned_by(webview.label());
    if stale.is_empty() {
        return;
    }
    let pool = Arc::clone(&state.sessions.pool);
    tauri::async_runtime::spawn(async move {
        for session_id in stale {
            // One closed meanwhile (the connection was deleted) is already gone.
            let _ = pool.close(&session_id).await;
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // The menu bar is macOS's; on Windows and Linux an app menu would become a File/Edit row inside the window,
    // so there the frontend opens the same menu as a popup from its ≡ button (`menu::popup`).
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build);
    builder
        .plugin(tauri_plugin_dialog::init())
        // Settings > General: Release Notes and Report a Problem open GitHub in the browser.
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // The platform the frontend lays its window out for; read synchronously in the page.
        .plugin(tauri_plugin_os::init())
        .on_menu_event(menu::forward)
        .on_window_event(menu::quit_on_close)
        .on_page_load(close_sessions_of_reloaded_window)
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            app.manage(build_state(
                ConnectionStore::new(config_dir.join(CONNECTIONS_FILE)),
                HistoryService::new(data_dir.join(HISTORY_FILE)),
                SavedQueryStore::new(data_dir.join(SAVED_QUERIES_FILE)),
                KnownHosts::for_user(data_dir.join(KNOWN_HOSTS_FILE)),
                sessions::commands::session_listeners(app.handle()),
                open_secret_store(&app.config().identifier, &data_dir)?,
            )?);
            app.manage(start_mcp(app.handle(), &config_dir, &data_dir)?);
            app.manage(connections::import::ImportScans::default());
            app.manage(backup::commands::BackupHost::new(
                data_dir.join(BACKUPS_FILE),
            ));
            app.manage(data_search::commands::DataSearchHost::default());
            app.manage(UpdateService::new(UpdatePreferencesStore::new(
                config_dir.join(updates::PREFERENCES_FILE),
            )));
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window(menu::MAIN_WINDOW) {
                full_screen::observe(&window);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::quit_app,
            commands::app::open_settings,
            commands::app::open_app_menu,
            connections::commands::list_connections,
            connections::commands::save_connection,
            connections::commands::connection_password,
            connections::commands::connection_ssh_secret,
            connections::commands::trust_ssh_host_key,
            connections::commands::connection_layout,
            connections::commands::save_connection_layout,
            connections::commands::delete_connection,
            connections::commands::duplicate_connection,
            connections::commands::test_connection,
            connections::commands::create_database_file,
            connections::import::commands::scan_connection_imports,
            connections::import::commands::import_connections,
            sessions::commands::open_session,
            admin::commands::open_admin_session,
            admin::commands::admin_options,
            admin::commands::list_server_processes,
            admin::commands::cancel_server_query,
            admin::commands::kill_server_session,
            admin::commands::preview_database_change,
            admin::commands::apply_database_change,
            admin::commands::list_server_users,
            admin::commands::list_user_grants,
            admin::commands::preview_user_change,
            admin::commands::apply_user_change,
            sessions::commands::close_session,
            sessions::commands::run_statement,
            sessions::commands::fetch_page,
            sessions::commands::sort_result,
            sessions::commands::fetch_more,
            sessions::commands::release_result,
            sessions::commands::browse_table,
            sessions::commands::count_table_rows,
            sessions::commands::cancel_row_count,
            sessions::commands::cancel_statement,
            sessions::commands::session_time_zone,
            sessions::commands::session_connection_status,
            sessions::commands::reconnect_session,
            sessions::commands::list_databases,
            sessions::commands::switch_database,
            sessions::commands::load_schema,
            sessions::commands::load_columns,
            sessions::commands::load_table_structure,
            sessions::commands::load_schema_diagram,
            commands::schema_objects::load_schema_objects,
            commands::schema_objects::load_object_definition,
            definitions::commands::preview_object_definition,
            definitions::commands::apply_object_definition,
            sessions::commands::apply_edits,
            sessions::commands::transaction_state,
            sessions::commands::set_manual_commit,
            sessions::commands::set_begin_on_reads,
            sessions::commands::commit_transaction,
            sessions::commands::rollback_transaction,
            sessions::commands::preview_edits,
            sessions::commands::row_key_filter,
            sessions::commands::load_key_row,
            sessions::commands::apply_schema_changes,
            sessions::commands::preview_schema_changes,
            export::commands::export_to_string,
            export::commands::export_to_file,
            import::commands::preview_import,
            import::commands::import_file,
            import::commands::stop_import,
            backup::commands::default_backup_folder,
            backup::commands::list_backup_schemas,
            backup::commands::backup_database,
            backup::commands::list_backups,
            backup::commands::restore_backup,
            backup::commands::stop_backup_job,
            backup::commands::reveal_backup,
            data_search::commands::search_data,
            data_search::commands::stop_data_search,
            sql::commands::split_statements,
            sql::commands::statement_at,
            sql::commands::statement_parameters,
            sql::commands::check_sql,
            sql_files::commands::read_sql_file,
            sql_files::commands::write_sql_file,
            sql_files::commands::sql_file_stamp,
            diagram_export::commands::write_diagram_image,
            plan::commands::explain_statement,
            history::commands::list_history,
            history::commands::delete_history_entry,
            history::commands::clear_history,
            saved_queries::commands::list_saved_queries,
            saved_queries::commands::save_query,
            saved_queries::commands::rename_query,
            saved_queries::commands::delete_query,
            saved_queries::commands::move_query,
            saved_queries::commands::list_query_folders,
            saved_queries::commands::create_query_folder,
            saved_queries::commands::rename_query_folder,
            saved_queries::commands::set_query_folder_collapsed,
            saved_queries::commands::delete_query_folder,
            saved_queries::commands::load_query_order,
            saved_queries::commands::save_query_order,
            saved_queries::commands::load_open_tabs,
            saved_queries::commands::save_open_tabs,
            saved_queries::commands::load_diagram_layout,
            saved_queries::commands::save_diagram_layout,
            mcp::commands::mcp_status,
            mcp::commands::set_mcp_enabled,
            mcp::commands::set_mcp_connection_access,
            mcp::commands::set_mcp_connection_user,
            mcp::commands::clear_mcp_connection_user,
            mcp::commands::set_mcp_hidden,
            mcp::commands::check_mcp_login,
            mcp::commands::set_mcp_connection_protected,
            mcp::commands::preview_mcp_read_only_user,
            mcp::commands::create_mcp_read_only_user,
            mcp::commands::list_mcp_activity,
            mcp::commands::clear_mcp_activity,
            mcp::commands::reveal_mcp_activity_log,
            mcp::commands::cancel_mcp_call,
            mcp::commands::add_mcp_to_claude_code,
            mcp::commands::add_mcp_to_app,
            mcp::commands::remove_mcp_from_claude_code,
            mcp::commands::remove_mcp_from_app,
            updates::commands::update_preferences,
            updates::commands::set_check_for_updates,
            updates::commands::check_for_update,
            updates::commands::download_update,
            updates::commands::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}

/// Loads the sharing settings, starts listening for the bridge and returns what Settings needs. The server
/// listens even with its switch off: every call then gets a refusal that says how to turn it on, instead of
/// a dead socket.
fn start_mcp(
    app: &tauri::AppHandle,
    config_dir: &std::path::Path,
    data_dir: &std::path::Path,
) -> Result<mcp::McpHost, Box<dyn Error>> {
    let state = app.state::<AppState>();
    let settings_path = config_dir.join(mcp::SETTINGS_FILE);
    let access = match mcp::AccessStore::load(&settings_path) {
        Ok(access) => access,
        Err(error) => {
            // Sharing starts off rather than the app not starting; the bad file is kept for a look.
            log::error!("{error}; moving it aside and starting with nothing shared");
            std::fs::rename(&settings_path, settings_path.with_extension("json.invalid"))?;
            mcp::AccessStore::load(&settings_path)?
        }
    };
    let activity = mcp::ActivityLog::new(data_dir.join(mcp::ACTIVITY_FILE))
        .with_listener(mcp::commands::activity_listener(app.clone()));
    let service = mcp::McpService::new(
        Arc::clone(&state.sessions.pool),
        Arc::clone(&state.sessions.catalog),
        Arc::clone(state.connections()),
        Arc::new(access),
        Arc::clone(state.secrets()),
        Arc::new(activity),
    )
    .with_proposal_listener(mcp::commands::proposal_listener(app.clone()))
    .with_draft_listener(mcp::commands::draft_listener(app.clone()))
    .with_call_listener(mcp::commands::call_listener(app.clone()));
    let server = Arc::new(
        mcp::McpServer::new(Arc::new(service))
            .with_clients_listener(mcp::commands::clients_listener(app.clone())),
    );
    let socket = mcp::bridge_address(data_dir);
    tauri::async_runtime::spawn(Arc::clone(&server).serve(socket.clone()));
    let bridge = std::env::current_exe()?
        .parent()
        .map(|dir| {
            dir.join(format!(
                "{}{}",
                mcp::BRIDGE_NAME,
                std::env::consts::EXE_SUFFIX
            ))
        })
        .unwrap_or_default();
    #[cfg(target_os = "linux")]
    let bridge = mcp::appimage_bridge::stable_path(bridge, data_dir);
    // Settings asks where Codex's config is; the answer may need the login shell, which takes a moment.
    mcp::prefetch_codex_home();
    Ok(mcp::McpHost {
        server,
        socket,
        bridge,
    })
}

fn build_state(
    connections: ConnectionStore,
    history: HistoryService,
    saved_queries: SavedQueryStore,
    known_hosts: KnownHosts,
    listeners: SessionListeners,
    secrets: Arc<dyn SecretStore>,
) -> Result<AppState, Box<dyn Error>> {
    let mut registry = DriverRegistry::default();
    registry.register(Arc::new(PostgresConnector::new()));
    registry.register(Arc::new(MySqlConnector::new()));
    registry.register(Arc::new(MySqlConnector::mariadb()));
    registry.register(Arc::new(SqliteConnector::new()));
    Ok(AppState::new(
        registry,
        connections,
        secrets,
        history,
        saved_queries,
        known_hosts,
        listeners,
    ))
}

/// The system's credential store. A Linux desktop may have no Secret Service running: the app starts anyway,
/// with a store that reports itself unavailable, so only saving or reading a password fails. Secrets are filed
/// under the app's identifier, so a build with another identifier never reads or writes the installed app's.
#[cfg(all(
    any(target_os = "macos", windows, target_os = "linux"),
    not(feature = "qa-secrets")
))]
fn open_secret_store(
    service: &str,
    _data_dir: &Path,
) -> Result<Arc<dyn SecretStore>, Box<dyn Error>> {
    match crate::secrets::NativeSecretStore::new(service) {
        Ok(store) => Ok(Arc::new(store)),
        Err(error) => {
            log::error!("could not open the system's credential store: {error}");
            Ok(Arc::new(crate::secrets::UnavailableSecretStore))
        }
    }
}

/// A test build's passwords, in a plain file of its data folder: see the `qa-secrets` feature.
#[cfg(feature = "qa-secrets")]
fn open_secret_store(
    _service: &str,
    data_dir: &Path,
) -> Result<Arc<dyn SecretStore>, Box<dyn Error>> {
    Ok(Arc::new(crate::secrets::FileSecretStore::new(
        data_dir.join("qa-secrets.json"),
    )))
}

#[cfg(not(any(
    target_os = "macos",
    windows,
    target_os = "linux",
    feature = "qa-secrets"
)))]
fn open_secret_store(
    _service: &str,
    _data_dir: &Path,
) -> Result<Arc<dyn SecretStore>, Box<dyn Error>> {
    Ok(Arc::new(crate::secrets::UnavailableSecretStore))
}
