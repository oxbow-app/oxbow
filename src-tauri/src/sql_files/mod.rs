//! `.sql` files a query tab is tied to: reading one, writing it back, and telling whether it changed on
//! disk since. A file's stamp (its modification time and size) is what "changed" means; the frontend keeps
//! the stamp it last read or wrote and passes it back.

pub mod commands;
mod service;

pub use service::{FileStamp, SqlFile, SqlFileError, file_stamp, read_file, write_file};
