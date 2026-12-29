use std::io::BufWriter;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use super::ExportError;

/// Output buffer of an export file: big enough that a batch of rows rarely reaches the disk on its own.
const BUFFER_BYTES: usize = 256 * 1024;

/// A file written in full or not at all: the export goes to a temp file in the destination's folder, and
/// `commit` renames it over the destination. Dropped without `commit` (an error, a cancel), the temp file is
/// deleted and an existing file at the destination is left as it was.
pub struct AtomicFile {
    destination: PathBuf,
    writer: BufWriter<NamedTempFile>,
}

impl AtomicFile {
    pub fn create(destination: &Path) -> Result<Self, ExportError> {
        let folder = match destination.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        let temp = temp_builder().tempfile_in(folder)?;
        Ok(Self {
            destination: destination.to_owned(),
            writer: BufWriter::with_capacity(BUFFER_BYTES, temp),
        })
    }

    pub fn writer(&mut self) -> &mut BufWriter<NamedTempFile> {
        &mut self.writer
    }

    /// Flushes the export to disk and moves it to the destination, replacing what was there.
    pub fn commit(self) -> Result<(), ExportError> {
        let temp = self
            .writer
            .into_inner()
            .map_err(|error| ExportError::from(error.into_error()))?;
        temp.as_file().sync_all()?;
        temp.persist(&self.destination)
            .map_err(|error| ExportError::from(error.error))?;
        Ok(())
    }
}

/// Temp files are private (0600) by default; an export is an ordinary document, readable like any file the
/// user saves (0644, before the umask).
#[cfg(unix)]
fn temp_builder() -> tempfile::Builder<'static, 'static> {
    use std::os::unix::fs::PermissionsExt;

    let mut builder = tempfile::Builder::new();
    builder.permissions(std::fs::Permissions::from_mode(0o644));
    builder
}

#[cfg(not(unix))]
fn temp_builder() -> tempfile::Builder<'static, 'static> {
    tempfile::Builder::new()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_file_is_not_private_like_a_temp_file() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.csv");
        AtomicFile::create(&path).unwrap().commit().unwrap();

        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o044,
            0o044,
            "group and others can read it: {mode:o}"
        );
    }

    #[test]
    fn commit_moves_the_content_to_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.csv");
        let mut file = AtomicFile::create(&path).unwrap();

        file.writer().write_all(b"a,b\r\n").unwrap();
        file.commit().unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"a,b\r\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn dropping_without_commit_leaves_the_existing_file_and_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.csv");
        std::fs::write(&path, b"old").unwrap();
        let mut file = AtomicFile::create(&path).unwrap();

        file.writer().write_all(b"new, half written").unwrap();
        drop(file);

        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_missing_folder_is_a_write_error() {
        let dir = tempfile::tempdir().unwrap();

        let result = AtomicFile::create(&dir.path().join("gone/out.csv"));

        assert!(matches!(result, Err(ExportError::WriteFailed { .. })));
    }
}
