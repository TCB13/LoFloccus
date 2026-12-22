//! LoFloccus: a small WebDAV server that lets Floccus sync bookmarks to a local folder.
//!
//! Everything that can be tested without a window lives in this library.

pub mod controller;
pub mod netinfo;
pub mod platform;
pub mod server;
pub mod settings;
pub mod ui;
pub mod update;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
