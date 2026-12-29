//! The few things GPUI does not cover the same way on desktop and web: file
//! dialogs, saving and the recovery session.

use std::path::PathBuf;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
pub use native::*;
#[cfg(target_family = "wasm")]
pub use web::*;

/// A file the user picked.
pub struct OpenedFile {
    pub name: String,
    /// Where it can be saved again. Browsers do not tell.
    pub path: Option<PathBuf>,
    pub bytes: Vec<u8>,
}

/// Where a file went.
pub struct SavedFile {
    pub name: String,
    pub path: Option<PathBuf>,
}

/// A tool that another assistant wants to use on the open map.
pub struct LiveCall {
    pub tool: String,
    pub args: serde_json::Value,
    pub answer: futures::channel::oneshot::Sender<anyhow::Result<String>>,
}

/// A newer version of the app.
#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub notes: String,
    #[cfg(not(target_family = "wasm"))]
    pub update: cybermind_update::Update,
}
