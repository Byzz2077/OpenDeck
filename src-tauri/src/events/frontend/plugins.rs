use super::Error;

use crate::plugins::{SpawnRequest, deactivate_plugin, initialise_plugin};
use crate::shared::{config_dir, log_dir};
use crate::store::profiles::{acquire_locks, get_instance};

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, command};
use tokio::fs;

#[derive(serde::Serialize)]
pub struct PluginInfo {
	id: String,
	name: String,
	author: String,
	icon: String,
	version: String,
	/// The website of the plugin.
	url: Option<String>,
	has_settings_interface: bool,
	builtin: bool,
	registered: bool,
}

#[command]
pub async fn list_plugins(app: AppHandle) -> Result<Vec<PluginInfo>, Error> {
	let mut plugins = vec![];

	let mut entries = match fs::read_dir(&config_dir().join("plugins")).await {
		Ok(entries) => entries,
		Err(error) => return Err(anyhow::Error::from(error).into()),
	};

	let registered = crate::events::registered_plugins().await;
	let builtins = match app.path().resolve("plugins", tauri::path::BaseDirectory::Resource).map(std::fs::read_dir) {
		Ok(Ok(entries)) => entries.flatten().map(|x| x.file_name().to_str().unwrap().to_owned()).collect(),
		_ => vec![],
	};

	while let Ok(Some(entry)) = entries.next_entry().await {
		if let Ok(Some(path)) = crate::plugins::resolve_plugin_entry(&entry.path()) {
			let id = path.file_name().unwrap().to_str().unwrap().to_owned();
			let Ok(manifest) = crate::plugins::manifest::read_manifest(&path) else {
				continue;
			};
			plugins.push(PluginInfo {
				name: manifest.name,
				author: manifest.author,
				icon: crate::shared::convert_icon(path.join(manifest.icon).to_str().unwrap().to_owned()),
				version: manifest.version,
				url: manifest.url,
				has_settings_interface: manifest.has_settings_interface.unwrap_or(false),
				builtin: builtins.contains(&id),
				registered: registered.contains(&id),
				id,
			});
		}
	}

	Ok(plugins)
}

async fn download(url: &str) -> Result<Vec<u8>, anyhow::Error> {
	Ok(reqwest::get(url).await?.error_for_status()?.bytes().await?.to_vec())
}

/// Move an installed plugin out of the way, so that it can be put back if its update fails.
async fn back_up(plugin: &Path, backup: &Path) -> std::io::Result<()> {
	// A backup that was left behind by an earlier attempt would be in the way.
	let _ = fs::remove_dir_all(backup).await;
	if let Some(parent) = backup.parent() {
		fs::create_dir_all(parent).await?;
	}
	// Windows may take a moment to let go of the files of a process that has ended.
	for _ in 0..20 {
		if fs::rename(plugin, backup).await.is_ok() {
			return Ok(());
		}
		tokio::time::sleep(Duration::from_millis(100)).await;
	}
	fs::rename(plugin, backup).await
}

#[command]
pub async fn install_plugin(app: AppHandle, url: Option<String>, file: Option<String>, fallback_id: Option<String>) -> Result<(), Error> {
	let bytes = match (file, url) {
		(Some(path), _) => fs::read(path).await?,
		(None, Some(url)) => download(&url).await?,
		(None, None) => return Err(Error::new("no plugin to install was given".to_owned())),
	};

	let id = match crate::zip_extract::dir_name(std::io::Cursor::new(&bytes)) {
		Ok(id) => {
			log::trace!("Found directory with name {id} within archive");
			id
		}
		Err(error) => match fallback_id {
			Some(id) => format!("{id}.sdPlugin"),
			None => return Err(anyhow::Error::from(error).into()),
		},
	};

	deactivate_plugin(&app, &id).await?;

	let plugins = config_dir().join("plugins");
	let (actual, backup) = (plugins.join(&id), config_dir().join("temp").join(&id));
	let tx = (*app.state::<mpsc::Sender<SpawnRequest>>()).clone();
	if actual.exists()
		&& let Err(error) = back_up(&actual, &backup).await
	{
		let _ = initialise_plugin(actual, tx).await;
		send_will_appear(&id).await;
		return Err(error.into());
	}

	let installed = match crate::zip_extract::extract(std::io::Cursor::new(bytes), &plugins, Some(&id)) {
		Ok(()) => initialise_plugin(actual.clone(), tx.clone()).await,
		Err(error) => Err(error.into()),
	};
	if let Err(error) = installed {
		log::warn!("Failed to install plugin at {}: {error:#}", actual.display());
		let _ = fs::remove_dir_all(&actual).await;
		if backup.exists() {
			fs::rename(&backup, &actual).await?;
			let _ = initialise_plugin(actual, tx).await;
			send_will_appear(&id).await;
		} else {
			crate::plugins::remove_actions(&id).await;
		}
		return Err(error.into());
	}
	let _ = fs::remove_dir_all(&backup).await;

	// The new plugin process starts without knowing about the plugin's existing action
	// instances, so tell it about them, as reloading a plugin does.
	send_will_appear(&id).await;

	use tauri_plugin_aptabase::EventTracker;
	let _ = app.track_event("plugin_installed", Some(serde_json::json!({ "id": id.strip_suffix(".sdPlugin").unwrap_or(&id) })));

	Ok(())
}

#[command]
pub async fn remove_plugin(app: AppHandle, id: String) -> Result<(), Error> {
	let locks = acquire_locks().await;
	let all = locks.profile_stores.all_from_plugin(&id);
	drop(locks);

	for context in all {
		super::instances::remove_instance(context).await?;
	}

	deactivate_plugin(&app, &id).await?;
	if let Err(error) = fs::remove_dir_all(config_dir().join("plugins").join(&id)).await {
		return Err(anyhow::Error::from(error).into());
	}

	crate::plugins::remove_actions(&id).await;

	let _ = fs::remove_file(log_dir().join("plugins").join(format!("{id}.log"))).await;
	let _ = fs::remove_file(config_dir().join("settings").join(format!("{id}.json"))).await;

	Ok(())
}

/// Sends willAppear for every action instance of a plugin, e.g. after its process was restarted.
async fn send_will_appear(id: &str) {
	let locks = acquire_locks().await;
	let all = locks.profile_stores.all_from_plugin(id);

	for context in all {
		if let Ok(Some(instance)) = get_instance(&context, &locks).await {
			let _ = crate::events::outbound::will_appear::will_appear(instance).await;
		}
	}
}

#[command]
pub async fn reload_plugin(app: AppHandle, id: String) {
	let _ = deactivate_plugin(&app, &id).await;
	let tx = (*app.state::<mpsc::Sender<SpawnRequest>>()).clone();
	let _ = initialise_plugin(config_dir().join("plugins").join(&id), tx).await;

	send_will_appear(&id).await;

	if let Some(window) = app.get_webview_window("main") {
		let _ = window.emit("plugin_reloaded", &id);
	}
}

#[command]
pub async fn show_settings_interface(plugin: String) -> Result<(), Error> {
	crate::events::outbound::settings::show_settings_interface(&plugin).await?;
	Ok(())
}
