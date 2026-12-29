use std::path::{Path, PathBuf};

/// Where the sources keep their files on this computer: the user's folders and the environment that
/// overrides them. The command fills it from the system; tests point it at fixture folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocations {
    pub home: PathBuf,
    /// Per-user application data: `~/Library/Application Support` on macOS, `$XDG_DATA_HOME` (or
    /// `~/.local/share`) on Linux, `%APPDATA%` on Windows.
    pub data_dir: PathBuf,
    /// Per-user configuration: `~/Library/Application Support` on macOS, `~/.config` on Linux, `%APPDATA%` on
    /// Windows.
    pub config_dir: PathBuf,
    /// `PGPASSFILE`, which replaces the default password file.
    pub pgpass_file: Option<PathBuf>,
    /// The login name (`USER`, `USERNAME`), MySQL's user when an option file names none.
    pub login_name: Option<String>,
}

impl SourceLocations {
    /// PostgreSQL's password file: `PGPASSFILE`, else `%APPDATA%\postgresql\pgpass.conf` on Windows and
    /// `~/.pgpass` elsewhere.
    pub fn pgpass(&self) -> PathBuf {
        if let Some(file) = &self.pgpass_file {
            return file.clone();
        }
        if cfg!(windows) {
            return self.data_dir.join("postgresql").join("pgpass.conf");
        }
        self.home.join(".pgpass")
    }

    pub fn my_cnf(&self) -> PathBuf {
        self.home.join(".my.cnf")
    }

    /// DBeaver's workspaces: under the data folder on Linux and Windows, under `~/Library` on macOS.
    pub fn dbeaver_workspaces(&self) -> Vec<PathBuf> {
        let mut roots = vec![workspace(&self.data_dir)];
        let library = workspace(&self.home.join("Library"));
        if !roots.contains(&library) {
            roots.push(library);
        }
        roots
    }

    /// The JetBrains configuration folder, which holds one folder per IDE version (`DataGrip2025.2`).
    pub fn jetbrains(&self) -> PathBuf {
        self.config_dir.join("JetBrains")
    }

    /// DataGrip's default folder for new projects.
    pub fn datagrip_projects(&self) -> PathBuf {
        self.home.join("DataGripProjects")
    }

    pub fn tableplus_connections(&self) -> PathBuf {
        self.data_dir
            .join("com.tinyapp.TablePlus")
            .join("Data")
            .join("Connections.plist")
    }
}

fn workspace(parent: &Path) -> PathBuf {
    parent.join("DBeaverData").join("workspace6")
}

/// The subfolders of `dir`, sorted by name; none when it cannot be read.
pub fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// The file name of `path`, for notes that name a file without saying where it is.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
