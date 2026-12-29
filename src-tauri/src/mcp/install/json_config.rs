//! Clients whose configuration is a JSON file with an `mcpServers` object keyed by server name: Claude
//! Desktop, Cursor, Windsurf, Antigravity and Gemini CLI write it, and Claude Code's `~/.claude.json` has the same shape.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    InstallError, Registration, bridge_arguments, read_existing, registration_of, save_config,
};

/// The entry every one of these clients keeps for Oxbow in `mcpServers`.
fn server_entry(bridge: &Path, socket: &Path) -> Value {
    json!({ "command": bridge.display().to_string(), "args": bridge_arguments(socket) })
}

/// Adds (or replaces) `mcpServers.<name>` in `config`, keeping everything else. An Oxbow entry under another
/// casing of `name` (`oxbow` from older versions) is replaced too. The file is created when missing or empty. An existing file is copied to `<name>.bak` first and replaced atomically; one that is not
/// a JSON object is refused and left alone. Blocking.
pub fn add(config: &Path, name: &str, bridge: &Path, socket: &Path) -> Result<(), InstallError> {
    let existing = read_existing(config)?;
    let mut root = match existing.as_deref().map(str::trim) {
        None | Some("") => Value::Object(Map::new()),
        Some(text) => serde_json::from_str(text).map_err(|error| {
            InstallError::Failed(format!(
                "{} is not valid JSON ({error}), so Oxbow left it untouched. Fix or remove it and try again.",
                config.display()
            ))
        })?,
    };
    let not_an_object = |what: &str| {
        InstallError::Failed(format!(
            "{} has {what} that is not a JSON object, so Oxbow left it untouched.",
            config.display()
        ))
    };
    let Some(root) = root.as_object_mut() else {
        return Err(not_an_object("a top level"));
    };
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(servers) = servers.as_object_mut() else {
        return Err(not_an_object("an `mcpServers` entry"));
    };
    servers.retain(|key, _| !key.eq_ignore_ascii_case(name));
    servers.insert(name.to_owned(), server_entry(bridge, socket));

    let mut text = serde_json::to_string_pretty(root)
        .map_err(|error| InstallError::Failed(error.to_string()))?;
    text.push('\n');
    save_config(config, existing.is_some(), &text)
}

/// Removes `mcpServers.<name>` from `config`, in any casing, keeping everything else. A missing file or entry
/// is already removed. The file is copied to `<name>.bak` first and replaced atomically; one that is not valid JSON is
/// refused and left alone. Blocking.
pub fn remove(config: &Path, name: &str) -> Result<(), InstallError> {
    let Some(text) = read_existing(config)? else {
        return Ok(());
    };
    if text.trim().is_empty() {
        return Ok(());
    }
    let mut root: Value = serde_json::from_str(&text).map_err(|error| {
        InstallError::Failed(format!(
            "{} is not valid JSON ({error}), so Oxbow left it untouched. Fix it and try again.",
            config.display()
        ))
    })?;
    let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let before = servers.len();
    servers.retain(|key, _| !key.eq_ignore_ascii_case(name));
    if servers.len() == before {
        return Ok(());
    }
    let mut text = serde_json::to_string_pretty(&root)
        .map_err(|error| InstallError::Failed(error.to_string()))?;
    text.push('\n');
    save_config(config, true, &text)
}

/// Whether `config` registers this bridge under `name`. A missing or unreadable file is "not registered", and
/// an entry under another casing of `name` is out of date, so adding it again renames it.
pub fn registration(config: &Path, name: &str, bridge: &Path, socket: &Path) -> Registration {
    let Ok(text) = std::fs::read_to_string(config) else {
        return Registration::NotRegistered;
    };
    let Ok(root) = serde_json::from_str::<Value>(&text) else {
        return Registration::NotRegistered;
    };
    let Some(servers) = root.get("mcpServers").and_then(Value::as_object) else {
        return Registration::NotRegistered;
    };
    let Some(entry) = servers.get(name) else {
        let other_casing = servers.keys().any(|key| key.eq_ignore_ascii_case(name));
        return if other_casing {
            Registration::OutOfDate
        } else {
            Registration::NotRegistered
        };
    };
    let args = entry
        .get("args")
        .and_then(|args| serde_json::from_value::<Vec<String>>(args.clone()).ok());
    registration_of(
        entry.get("command").and_then(Value::as_str),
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

    const NAME: &str = "Oxbow";

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn paths(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        (dir.join("config.json"), bridge(dir), dir.join("mcp.sock"))
    }

    #[test]
    fn a_missing_config_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("Claude/claude_desktop_config.json");
        let (bridge, socket) = (bridge(dir.path()), dir.path().join("mcp.sock"));
        add(&config, NAME, &bridge, &socket).unwrap();
        assert_eq!(
            read(&config),
            json!({ "mcpServers": { "Oxbow": {
                "command": bridge.display().to_string(),
                "args": ["--socket", socket.display().to_string()],
            } } })
        );
        assert!(
            !dir.path()
                .join("Claude/claude_desktop_config.json.bak")
                .exists()
        );
    }

    #[test]
    fn an_empty_config_is_filled() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::write(&config, "").unwrap();
        add(&config, NAME, &bridge, &socket).unwrap();
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::Registered
        );
    }

    #[test]
    fn other_keys_and_servers_are_kept_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::write(
            &config,
            r#"{"zeta":1,"mcpServers":{"files":{"command":"x"},"oxbow":{"command":"/old/oxbow-mcp"}},"alpha":true}"#,
        )
        .unwrap();
        add(&config, NAME, &bridge, &socket).unwrap();

        let saved = read(&config);
        assert_eq!(saved["zeta"], 1);
        assert_eq!(saved["alpha"], true);
        assert_eq!(saved["mcpServers"]["files"], json!({ "command": "x" }));
        assert!(saved["mcpServers"].get("oxbow").is_none());
        assert_eq!(
            saved["mcpServers"]["Oxbow"]["command"],
            bridge.display().to_string()
        );
        let keys: Vec<&String> = saved.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["zeta", "mcpServers", "alpha"]);
    }

    #[test]
    fn invalid_json_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::write(&config, "{ not json").unwrap();
        let error = add(&config, NAME, &bridge, &socket).unwrap_err();
        assert!(error.to_string().contains("not valid JSON"), "{error}");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "{ not json");
        assert!(!dir.path().join("config.json.bak").exists());
    }

    #[test]
    fn a_config_that_is_not_an_object_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        for text in ["[1]", r#"{"mcpServers": []}"#] {
            std::fs::write(&config, text).unwrap();
            assert!(add(&config, NAME, &bridge, &socket).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
        }
    }

    #[test]
    fn the_previous_file_is_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        let before = r#"{"theme":"dark"}"#;
        std::fs::write(&config, before).unwrap();
        add(&config, NAME, &bridge, &socket).unwrap();
        let backup = dir.path().join("config.json.bak");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), before);
    }

    #[test]
    fn remove_takes_out_only_oxbow_and_backs_up() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        std::fs::write(
            &config,
            r#"{"theme": "dark", "mcpServers": {"other": {"command": "x"}}}"#,
        )
        .unwrap();
        add(&config, NAME, &bridge, &socket).unwrap();

        remove(&config, NAME).unwrap();

        assert_eq!(
            read(&config),
            json!({"theme": "dark", "mcpServers": {"other": {"command": "x"}}})
        );
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::NotRegistered
        );
        assert!(dir.path().join("config.json.bak").is_file());
    }

    #[test]
    fn removing_what_is_not_there_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (config, _, _) = paths(dir.path());

        remove(&config, NAME).unwrap();
        assert!(!config.exists());

        std::fs::write(&config, r#"{"theme": "dark"}"#).unwrap();
        remove(&config, NAME).unwrap();
        assert!(!dir.path().join("config.json.bak").exists());
    }

    #[test]
    fn registration_tells_current_from_out_of_date() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::NotRegistered
        );
        add(&config, NAME, &bridge, &socket).unwrap();
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::Registered
        );
        // The app moved: the registered bridge is no longer the current one.
        let moved = dir.path().join("moved/oxbow-mcp");
        assert_eq!(
            registration(&config, NAME, &moved, &socket),
            Registration::OutOfDate
        );
        // The registered bridge was deleted.
        std::fs::remove_file(&bridge).unwrap();
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::OutOfDate
        );
    }

    #[test]
    fn an_entry_from_an_older_version_reads_as_out_of_date_and_is_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let (config, bridge, socket) = paths(dir.path());
        let legacy = server_entry(&bridge, &socket);
        std::fs::write(
            &config,
            json!({ "mcpServers": { "oxbow": legacy } }).to_string(),
        )
        .unwrap();
        assert_eq!(
            registration(&config, NAME, &bridge, &socket),
            Registration::OutOfDate
        );

        add(&config, NAME, &bridge, &socket).unwrap();
        assert_eq!(
            read(&config),
            json!({ "mcpServers": { "Oxbow": server_entry(&bridge, &socket) } })
        );

        remove(&config, "oxbow").unwrap();
        assert_eq!(read(&config), json!({ "mcpServers": {} }));
    }
}
