use std::fs;
use std::path::Path;

use crate::sql_files::SqlFileError;

/// Writes `bytes` to `path`, replacing any file there (the save panel already asked about that). Fails with
/// the same file errors as the `.sql` files: the OS error stays in the log and the frontend gets the kind.
pub fn write_image(path: &Path, bytes: &[u8]) -> Result<(), SqlFileError> {
    fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_land_in_the_file_replacing_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diagram.png");
        fs::write(&path, b"old and longer content").unwrap();

        write_image(&path, &[0x89, b'P', b'N', b'G']).unwrap();

        assert_eq!(fs::read(&path).unwrap(), [0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn a_folder_that_does_not_exist_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing").join("diagram.png");

        assert!(matches!(
            write_image(&path, b"x"),
            Err(SqlFileError::SqlFileMissing)
        ));
    }
}
