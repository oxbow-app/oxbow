//! The image of a diagram (PNG or SVG) the frontend drew, written to the file the user chose in the save
//! panel. The drawing happens in the webview; this only puts the bytes on disk.

pub mod commands;
mod service;

pub use service::write_image;
