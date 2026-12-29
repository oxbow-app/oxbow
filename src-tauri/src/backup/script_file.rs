use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::MultiGzDecoder;

use super::BackupError;

/// The two bytes every gzip file starts with.
const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// Bytes read from the file per piece, to start with.
const PIECE_BYTES: usize = 1024 * 1024;

/// A `.sql` or `.sql.gz` script read piece by piece, so a file of any size never sits in memory whole.
/// Gzip is told by the file's first bytes, not by its name.
pub struct ScriptFile {
    reader: Box<dyn Read + Send>,
    /// Bytes of the file itself (compressed, for gzip) read so far: what progress is measured in.
    position: Arc<AtomicU64>,
    size: u64,
    piece_bytes: usize,
    ended: bool,
}

/// Counts the bytes that pass through, under the decompressor.
struct Counted {
    file: File,
    position: Arc<AtomicU64>,
}

impl Read for Counted {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.file.read(buffer)?;
        self.position.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

impl ScriptFile {
    pub fn open(path: &Path) -> Result<Self, BackupError> {
        let mut file = File::open(path).map_err(unreadable)?;
        let size = file.metadata().map_err(unreadable)?.len();
        let mut magic = [0; 2];
        let is_gzip = match file.read_exact(&mut magic) {
            Ok(()) => magic == GZIP_MAGIC,
            // Shorter than two bytes: not gzip, and nothing to run either.
            Err(_) => false,
        };
        let file = File::open(path).map_err(unreadable)?;
        let position = Arc::new(AtomicU64::new(0));
        let counted = BufReader::new(Counted {
            file,
            position: Arc::clone(&position),
        });
        let reader: Box<dyn Read + Send> = if is_gzip {
            Box::new(MultiGzDecoder::new(counted))
        } else {
            Box::new(counted)
        };
        Ok(Self {
            reader,
            position,
            size,
            piece_bytes: PIECE_BYTES,
            ended: false,
        })
    }

    /// The file's size on disk and how much of it was read.
    pub fn progress(&self) -> (u64, u64) {
        (
            self.position.load(Ordering::Relaxed).min(self.size),
            self.size,
        )
    }

    /// The next bytes of the script; empty once it has ended.
    pub fn next_piece(&mut self) -> Result<Vec<u8>, BackupError> {
        if self.ended {
            return Ok(Vec::new());
        }
        let mut piece = vec![0; self.piece_bytes];
        let mut filled = 0;
        while filled < piece.len() {
            let read = self.reader.read(&mut piece[filled..]).map_err(unreadable)?;
            if read == 0 {
                self.ended = true;
                break;
            }
            filled += read;
        }
        piece.truncate(filled);
        Ok(piece)
    }

    /// Asks for larger pieces from now on: a statement longer than a piece is scanned again with every
    /// piece added to it, so the pieces grow to keep that from adding up.
    pub fn grow_pieces(&mut self) {
        self.piece_bytes = (self.piece_bytes * 2).min(64 * PIECE_BYTES);
    }
}

fn unreadable(error: std::io::Error) -> BackupError {
    BackupError::RestoreFileUnreadable {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    fn whole(file: &mut ScriptFile) -> Vec<u8> {
        let mut all = Vec::new();
        loop {
            let piece = file.next_piece().unwrap();
            if piece.is_empty() {
                return all;
            }
            all.extend(piece);
        }
    }

    #[test]
    fn a_plain_script_is_read_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql");
        std::fs::write(&path, "SELECT 1;\n").unwrap();

        let mut file = ScriptFile::open(&path).unwrap();

        assert_eq!(whole(&mut file), b"SELECT 1;\n");
        assert_eq!(file.progress(), (10, 10));
    }

    #[test]
    fn gzip_is_told_by_the_bytes_whatever_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql");
        let mut encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        encoder.write_all(b"SELECT 1;\n").unwrap();
        encoder.finish().unwrap();

        let mut file = ScriptFile::open(&path).unwrap();

        assert_eq!(whole(&mut file), b"SELECT 1;\n");
        let (read, size) = file.progress();
        assert_eq!(read, size);
    }

    #[test]
    fn a_damaged_gzip_file_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sql.gz");
        std::fs::write(&path, [0x1f, 0x8b, 0x08, 0x00, 0xff, 0xff]).unwrap();

        let error = ScriptFile::open(&path).unwrap().next_piece().unwrap_err();

        assert!(matches!(error, BackupError::RestoreFileUnreadable { .. }));
    }

    #[test]
    fn a_missing_file_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();

        let error = ScriptFile::open(&dir.path().join("gone.sql")).err();

        assert!(matches!(
            error,
            Some(BackupError::RestoreFileUnreadable { .. })
        ));
    }
}
