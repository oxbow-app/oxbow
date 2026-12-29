use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;

use crate::export::AtomicFile;

use super::BackupError;

/// Compressed bytes held before they go to the file.
const FLUSH_BYTES: usize = 256 * 1024;

/// A gzip file of SQL text, written in full or not at all (see [`AtomicFile`]): dropped before
/// [`BackupFile::finish`], nothing is left at the destination.
pub struct BackupFile {
    file: AtomicFile,
    /// Compresses into memory; the compressed bytes move to `file` as they pile up, so the encoder never
    /// borrows the file.
    encoder: GzEncoder<Vec<u8>>,
}

impl BackupFile {
    /// Creates the destination's folder if it is missing.
    pub fn create(destination: &Path) -> Result<Self, BackupError> {
        if let Some(folder) = destination
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            std::fs::create_dir_all(folder).map_err(write_failed)?;
        }
        Ok(Self {
            file: AtomicFile::create(destination).map_err(write_failed)?,
            encoder: GzEncoder::new(Vec::new(), Compression::default()),
        })
    }

    pub fn write(&mut self, text: &str) -> Result<(), BackupError> {
        self.encoder
            .write_all(text.as_bytes())
            .map_err(write_failed)?;
        if self.encoder.get_ref().len() < FLUSH_BYTES {
            return Ok(());
        }
        let compressed = std::mem::take(self.encoder.get_mut());
        self.file
            .writer()
            .write_all(&compressed)
            .map_err(write_failed)
    }

    /// Ends the gzip stream and moves the file to its destination.
    pub fn finish(mut self) -> Result<(), BackupError> {
        let compressed = self.encoder.finish().map_err(write_failed)?;
        self.file
            .writer()
            .write_all(&compressed)
            .map_err(write_failed)?;
        self.file.commit().map_err(write_failed)
    }
}

fn write_failed(error: impl std::fmt::Display) -> BackupError {
    BackupError::BackupWriteFailed {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::GzDecoder;

    use super::*;

    #[test]
    fn the_file_is_gzip_of_what_was_written_in_a_folder_made_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("Oxbow Backups")
            .join("shop")
            .join("a.sql.gz");
        let mut file = BackupFile::create(&path).unwrap();
        let line = "INSERT INTO t VALUES (1);\n";
        for _ in 0..50_000 {
            file.write(line).unwrap();
        }
        file.finish().unwrap();

        let mut text = String::new();
        GzDecoder::new(std::fs::File::open(&path).unwrap())
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text.len(), line.len() * 50_000);
        assert!(text.starts_with(line));
    }

    #[test]
    fn a_backup_that_does_not_finish_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql.gz");
        let mut file = BackupFile::create(&path).unwrap();
        file.write("SELECT 1;\n").unwrap();
        drop(file);

        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
