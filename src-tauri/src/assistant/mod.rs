//! Lets AI apps prepare changes through the Model Context Protocol (MCP).
//!
//! AI apps start this program with `--mcp`, which translates between them and the running app (see `bridge`). The running app
//! answers on a local port that is only open while the user has turned the assistant on (see `server`). Changes are never made
//! directly, but collected in drafts, which the user accepts or denies (see `drafts`).

pub mod bridge;
pub mod commands;
pub mod drafts;
mod server;
mod setup;
mod tools;

pub use server::start;

use tauri::{Emitter, Manager};

fn emit(event: &str, payload: impl serde::Serialize + Clone) {
	if let Some(window) = crate::APP_HANDLE.get().and_then(|app| app.get_webview_window("main")) {
		let _ = window.emit(event, payload);
	}
}

/// Tell the UI that drafts have changed.
fn notify() {
	emit("assistant_changed", commands::overview());
}

/// Tell the UI that profiles were added, removed or changed.
fn notify_profiles() {
	emit("profiles_changed", ());
}

/// Things to do once when the app starts.
pub async fn init() {
	drafts::clean_up().await;
	if crate::store::get_settings().value.assistant {
		start();
	}
}
