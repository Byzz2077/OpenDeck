//! How AI apps are told to start the bridge.

use super::server::connection_file;

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::Manager;

const SERVER_NAME: &str = "OpenDeck";

#[derive(Serialize)]
pub struct Setup {
	command: String,
	args: Vec<String>,
	claude_installed: bool,
	claude_connected: bool,
}

fn command() -> Result<(String, Vec<String>)> {
	let connection = connection_file().to_string_lossy().into_owned();
	let bridge = |command: String| (command, vec!["--mcp".to_owned(), connection.clone()]);
	if let Ok(id) = std::env::var("FLATPAK_ID") {
		return Ok(("flatpak".to_owned(), vec!["run".to_owned(), id, "--mcp".to_owned(), connection]));
	}
	// The path of an executable inside of an AppImage is different each time.
	if let Ok(path) = std::env::var("APPIMAGE") {
		return Ok(bridge(path));
	}
	Ok(bridge(std::env::current_exe()?.to_string_lossy().into_owned()))
}

/// The configuration files of Claude Desktop. There can be two on Windows, as packaged apps have their own copy of the folder.
fn claude_config_files() -> Vec<PathBuf> {
	let paths = crate::APP_HANDLE.get().unwrap().path();
	let mut folders = vec![];
	if let Ok(path) = paths.config_dir() {
		folders.push(path.join("Claude"));
	}
	#[cfg(windows)]
	if let Ok(path) = paths.local_data_dir()
		&& let Ok(packages) = std::fs::read_dir(path.join("Packages"))
	{
		for package in packages.flatten().filter(|package| package.file_name().to_string_lossy().starts_with("Claude_")) {
			folders.push(package.path().join("LocalCache").join("Roaming").join("Claude"));
		}
	}
	folders.into_iter().filter(|folder| folder.is_dir()).map(|folder| folder.join("claude_desktop_config.json")).collect()
}

fn read_config(path: &PathBuf) -> Result<Value> {
	if !path.exists() {
		return Ok(json!({}));
	}
	let contents = std::fs::read_to_string(path)?;
	let contents = contents.trim_start_matches('\u{feff}').trim();
	if contents.is_empty() {
		return Ok(json!({}));
	}
	serde_json::from_str::<Value>(contents)
		.ok()
		.filter(Value::is_object)
		.with_context(|| format!("{} is not valid, so it was left as it is", path.display()))
}

pub fn get() -> Result<Setup> {
	let (command, args) = command()?;
	let files = claude_config_files();
	let expected = json!({ "command": command, "args": args });
	Ok(Setup {
		claude_installed: !files.is_empty(),
		claude_connected: !files.is_empty()
			&& files
				.iter()
				.all(|file| read_config(file).is_ok_and(|config| config["mcpServers"][SERVER_NAME]["command"] == expected["command"] && config["mcpServers"][SERVER_NAME]["args"] == expected["args"])),
		command,
		args,
	})
}

pub fn connect_claude(connect: bool) -> Result<()> {
	let (command, args) = command()?;
	let files = claude_config_files();
	if files.is_empty() {
		return Err(anyhow!("Claude Desktop was not found"));
	}
	for file in files {
		let mut config = read_config(&file)?;
		if connect {
			let servers = config.as_object_mut().unwrap().entry("mcpServers").or_insert_with(|| json!({}));
			servers
				.as_object_mut()
				.with_context(|| format!("{} is not valid, so it was left as it is", file.display()))?
				.insert(SERVER_NAME.to_owned(), json!({ "command": command, "args": args }));
		} else if let Some(servers) = config.get_mut("mcpServers").and_then(Value::as_object_mut) {
			servers.remove(SERVER_NAME);
		} else {
			continue;
		}

		let temporary = file.with_extension("json.opendeck");
		std::fs::write(&temporary, serde_json::to_string_pretty(&config)?)?;
		std::fs::rename(&temporary, &file)?;
	}
	Ok(())
}
