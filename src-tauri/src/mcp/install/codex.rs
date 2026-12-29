//! Codex: its CLI, app and IDE extension share `config.toml` in Codex's home (`$CODEX_HOME`, by default
//! `~/.codex`), where each server is a `[mcp_servers.<name>]` table. Edited with `toml_edit` so the user's
//! comments and layout stay. The file is edited rather than running `codex mcp add`: the Codex app does not
//! install the CLI, and an app opened from the Finder would not find it on its `PATH` anyway.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use toml_edit::{Array, DocumentMut, Item, Table, value};

use super::login_env::login_shell_var;
use super::{
    InstallError, Registration, SERVER_NAME, bridge_arguments, read_existing, registration_of,
    save_config,
};

const HOME_VARIABLE: &str = "CODEX_HOME";

/// `$CODEX_HOME` as the login shell exports it, read once: starting the shell takes a moment.
static SHELL_CODEX_HOME: OnceLock<Option<String>> = OnceLock::new();

/// Codex's home, as Codex itself finds it. Blocking the first time: may start the login shell.
pub fn codex_home(home: &Path) -> PathBuf {
    choose_codex_home(
        std::env::var(HOME_VARIABLE).ok(),
        || {
            SHELL_CODEX_HOME
                .get_or_init(|| login_shell_var(HOME_VARIABLE))
                .clone()
        },
        home,
    )
}

/// Reads `$CODEX_HOME` from the login shell now, on its own thread, so the first status does not wait for it.
pub fn prefetch_codex_home() {
    std::thread::spawn(|| SHELL_CODEX_HOME.get_or_init(|| login_shell_var(HOME_VARIABLE)));
}

/// Oxbow's own environment first (it was opened from a terminal), then the login shell's, then `~/.codex`.
/// Only an absolute path counts: a relative one would depend on the folder each client starts in.
fn choose_codex_home(
    from_process: Option<String>,
    from_shell: impl FnOnce() -> Option<String>,
    home: &Path,
) -> PathBuf {
    let absolute =
        |value: Option<String>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    absolute(from_process)
        .or_else(|| absolute(from_shell()))
        .unwrap_or_else(|| home.join(".codex"))
}

/// Sets `command` and `args` of `[mcp_servers.oxbow]` in `config`, creating the file or the table when
/// missing and keeping everything else, the table's other keys included. An existing file is copied to
/// `<name>.bak` first; one that is not valid TOML is refused and left alone. Blocking.
pub fn add(config: &Path, bridge: &Path, socket: &Path) -> Result<(), InstallError> {
    let existing = read_existing(config)?;
    let mut document = match existing.as_deref() {
        None => DocumentMut::new(),
        Some(text) => text.parse::<DocumentMut>().map_err(|error| {
            InstallError::Failed(format!(
                "{} is not valid TOML ({}), so Oxbow left it untouched. Fix it and try again.",
                config.display(),
                error.message()
            ))
        })?,
    };
    let not_a_table = |what: &str| {
        InstallError::Failed(format!(
            "{} has {what} that is not a table, so Oxbow left it untouched.",
            config.display()
        ))
    };
    let servers = document.entry("mcp_servers").or_insert_with(|| {
        // `[mcp_servers.oxbow]` alone, without an empty `[mcp_servers]` header above it.
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    let Some(servers) = servers.as_table_mut() else {
        return Err(not_a_table("an `mcp_servers` entry"));
    };
    let entry = servers
        .entry(SERVER_NAME)
        .or_insert_with(|| Item::Table(Table::new()));
    let Some(entry) = entry.as_table_mut() else {
        return Err(not_a_table("an `mcp_servers.oxbow` entry"));
    };
    entry.insert("command", value(bridge.display().to_string()));
    entry.insert(
        "args",
        value(bridge_arguments(socket).into_iter().collect::<Array>()),
    );
    save_config(config, existing.is_some(), &document.to_string())
}

/// Removes `[mcp_servers.oxbow]` from `config`, keeping the rest of the file as it was. A missing file or
/// table is already removed. The file is copied to `<name>.bak` first; one that is not valid TOML is refused
/// and left alone. Blocking.
pub fn remove(config: &Path) -> Result<(), InstallError> {
    let Some(text) = read_existing(config)? else {
        return Ok(());
    };
    let mut document = text.parse::<DocumentMut>().map_err(|error| {
        InstallError::Failed(format!(
            "{} is not valid TOML ({}), so Oxbow left it untouched. Fix it and try again.",
            config.display(),
            error.message()
        ))
    })?;
    let removed = document
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        .and_then(|servers| servers.remove(SERVER_NAME));
    if removed.is_none() {
        return Ok(());
    }
    save_config(config, true, &document.to_string())
}

/// Whether `config` registers this bridge. A missing or unreadable file is "not registered".
pub fn registration(config: &Path, bridge: &Path, socket: &Path) -> Registration {
    let Ok(text) = std::fs::read_to_string(config) else {
        return Registration::NotRegistered;
    };
    let Ok(document) = text.parse::<DocumentMut>() else {
        return Registration::NotRegistered;
    };
    let Some(entry) = document
        .get("mcp_servers")
        .and_then(Item::as_table_like)
        .and_then(|servers| servers.get(SERVER_NAME))
        .and_then(Item::as_table_like)
    else {
        return Registration::NotRegistered;
    };
    let args = entry.get("args").and_then(Item::as_array).and_then(|args| {
        args.iter()
            .map(|arg| arg.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    });
    registration_of(
        entry.get("command").and_then(Item::as_str),
        args,
        bridge,
        socket,
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::testing::bridge;
    use super::*;

    fn paths(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        (
            dir.join(".codex/config.toml"),
            bridge(dir),
            dir.join("mcp.sock"),
        )
    }

    #[test]
    fn remove_takes_out_only_the_oxbow_table() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(
            &config,
            "# my settings\nmodel = \"o3\"\n\n[mcp_servers.other]\ncommand = \"x\"\n",
        )
        .unwrap();
        add(&config, &bridge, &socket).unwrap();

        remove(&config).unwrap();

        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.contains("# my settings"));
        assert!(text.contains("[mcp_servers.other]"));
        assert!(!text.contains("oxbow"));
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::NotRegistered
        );
    }

    /// `path` made absolute on this platform: Windows also needs a drive.
    fn absolute(path: &str) -> String {
        if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_owned()
        }
    }

    #[test]
    fn codex_home_prefers_the_process_then_the_shell_then_the_default() {
        let home = Path::new("/Users/me");
        let shell = || Some(absolute("/Volumes/work/codex"));
        assert_eq!(
            choose_codex_home(Some(absolute("/opt/codex")), shell, home),
            PathBuf::from(absolute("/opt/codex"))
        );
        assert_eq!(
            choose_codex_home(None, shell, home),
            PathBuf::from(absolute("/Volumes/work/codex"))
        );
        assert_eq!(
            choose_codex_home(None, || None, home),
            PathBuf::from("/Users/me/.codex")
        );
    }

    #[test]
    fn a_relative_or_empty_codex_home_is_ignored() {
        let home = Path::new("/Users/me");
        assert_eq!(
            choose_codex_home(Some("codex".into()), || Some(String::new()), home),
            PathBuf::from("/Users/me/.codex")
        );
    }

    #[test]
    fn a_missing_config_gets_only_the_oxbow_table() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        add(&config, &bridge, &socket).unwrap();
        // The paths are TOML strings, quoted as `toml_edit` sees fit: literal ('…') when they hold
        // backslashes, as on Windows.
        let quoted = |path: &Path| value(path.display().to_string()).to_string();
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            format!(
                "[mcp_servers.oxbow]\ncommand = {}\nargs = [\"--socket\", {}]\n",
                quoted(&bridge),
                quoted(&socket)
            )
        );
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::Registered
        );
    }

    #[test]
    fn comments_settings_and_other_servers_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        let before = "# my settings\nmodel = \"gpt\"\n\n[mcp_servers.files]\ncommand = \"x\"\n";
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, before).unwrap();
        add(&config, &bridge, &socket).unwrap();

        let saved = std::fs::read_to_string(&config).unwrap();
        assert!(saved.starts_with(before), "{saved}");
        assert!(saved.contains("[mcp_servers.oxbow]"), "{saved}");
        let backup = config.with_file_name("config.toml.bak");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), before);
    }

    #[test]
    fn a_moved_app_updates_the_command_and_keeps_the_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(
            &config,
            "[mcp_servers.oxbow]\ncommand = \"/old/oxbow-mcp\"\nstartup_timeout_sec = 30\n",
        )
        .unwrap();
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::OutOfDate
        );
        add(&config, &bridge, &socket).unwrap();

        let saved = std::fs::read_to_string(&config).unwrap();
        assert!(saved.contains("startup_timeout_sec = 30"), "{saved}");
        assert!(!saved.contains("/old/oxbow-mcp"), "{saved}");
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::Registered
        );
    }

    #[test]
    fn invalid_toml_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        for text in ["model = ", "mcp_servers = 1"] {
            std::fs::write(&config, text).unwrap();
            assert!(add(&config, &bridge, &socket).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
        }
        assert!(!config.with_file_name("config.toml.bak").exists());
    }

    #[test]
    fn an_unregistered_config_reads_as_not_registered() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::NotRegistered
        );
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[mcp_servers.files]\ncommand = \"x\"\n").unwrap();
        assert_eq!(
            registration(&config, &bridge, &socket),
            Registration::NotRegistered
        );
    }
}
