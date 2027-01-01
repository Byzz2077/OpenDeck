pub mod info_param;
pub mod manifest;
mod webserver;

use crate::APP_HANDLE;
use crate::built_info::TARGET;
use crate::shared::{Action, CATEGORIES, Category, config_dir, convert_icon, is_flatpak, log_dir};

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, mpsc};
use std::{fs, path};

use tauri::{AppHandle, Manager};

use futures::StreamExt;
use tokio::net::{TcpListener, TcpStream};

use anyhow::anyhow;
use log::{error, warn};
use tokio::sync::{Mutex, RwLock};

enum PluginInstance {
	Webview,
	Process(Child),
}

pub static DEVICE_NAMESPACES: LazyLock<RwLock<HashMap<String, String>>> = LazyLock::new(|| RwLock::new(HashMap::new()));
static INSTANCES: LazyLock<Mutex<HashMap<String, PluginInstance>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub static PORT_BASE: LazyLock<u16> = LazyLock::new(|| {
	let mut base = 57116;
	loop {
		let websocket_result = std::net::TcpListener::bind(format!("127.0.0.1:{}", base));
		let webserver_result = std::net::TcpListener::bind(format!("127.0.0.1:{}", base + 2));
		if websocket_result.is_ok() && webserver_result.is_ok() {
			log::debug!("Using ports {} and {}", base, base + 2);
			break;
		}
		base += 1;
	}
	base
});

/// Attach a kernel-enforced "die when parent dies" signal to a plugin child process.
#[cfg(target_os = "linux")]
fn attach_parent_death_signal(command: &mut Command) {
	use std::os::unix::process::CommandExt;
	// SAFETY: `libc::prctl` is async-signal-safe.
	unsafe {
		command.pre_exec(move || {
			if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) != 0 {
				return Err(std::io::Error::last_os_error());
			}
			Ok(())
		});
	}
}

/// Put the actions of a plugin in their category, in place of the ones that an earlier version of it may have had.
fn replace_actions(categories: &mut HashMap<String, Category>, plugin: &str, name: String, icon: Option<String>, actions: Vec<Action>) {
	if !actions.is_empty() {
		let category = categories.entry(name.clone()).or_insert_with(|| Category { icon, actions: vec![] });
		// The order of the list should not depend on which plugin was reloaded last.
		let position = category.actions.iter().position(|action| action.plugin == plugin).unwrap_or(category.actions.len());
		let later = category.actions.split_off(position);
		category.actions.extend(actions.iter().cloned());
		category.actions.extend(later.into_iter().filter(|old| old.plugin != plugin));
	}
	for (other, category) in categories.iter_mut() {
		let is_new = |action: &Action| *other == name && action.plugin == plugin;
		category
			.actions
			.retain(|old| is_new(old) || (old.plugin != plugin && !actions.iter().any(|action| action.uuid == old.uuid)));
	}
	categories.retain(|_, category| !category.actions.is_empty());
}

/// Remove the actions of a plugin that is not installed any more.
pub async fn remove_actions(plugin: &str) {
	replace_actions(&mut *CATEGORIES.write().await, plugin, String::new(), None, vec![]);
}

/// Whether the output of `node --version` belongs to a version that plugins can use.
fn is_supported_node(version: &str) -> bool {
	semver::Version::parse(version.trim().trim_start_matches('v')).is_ok_and(|version| version.major >= 20)
}

pub type SpawnRequest = Box<dyn FnOnce() -> Result<(String, Command), anyhow::Error> + Send>;

/// Initialise a plugin from a given directory.
pub async fn initialise_plugin(path: path::PathBuf, spawner_tx: mpsc::Sender<SpawnRequest>) -> anyhow::Result<()> {
	let plugin_uuid = path.file_name().unwrap().to_str().unwrap().to_owned();
	let plugin_uuid_2 = plugin_uuid.clone();

	let mut manifest = manifest::read_manifest(&path)?;

	if let Some(icon) = manifest.category_icon {
		let category_icon_path = path.join(icon);
		manifest.category_icon = Some(convert_icon(category_icon_path.to_string_lossy().to_string()));
	}

	for action in &mut manifest.actions {
		plugin_uuid.clone_into(&mut action.plugin);

		let action_icon_path = path.join(action.icon.clone());
		action.icon = convert_icon(action_icon_path.to_str().unwrap().to_owned());

		if !action.property_inspector.is_empty() {
			action.property_inspector = path.join(&action.property_inspector).to_string_lossy().to_string();
		} else if let Some(ref property_inspector) = manifest.property_inspector_path {
			action.property_inspector = path.join(property_inspector).to_string_lossy().to_string();
		}

		if let Some(encoder) = &mut action.encoder {
			if !encoder.icon.is_empty() {
				let encoder_icon_path = path.join(encoder.icon.clone());
				encoder.icon = convert_icon(encoder_icon_path.to_str().unwrap().to_owned());
			}

			if !encoder.background.is_empty() {
				let encoder_background_path = path.join(encoder.background.clone());
				encoder.background = convert_icon(encoder_background_path.to_str().unwrap().to_owned());
			}
		}

		for state in &mut action.states {
			if state.image == "actionDefaultImage" {
				state.image.clone_from(&action.icon);
			} else {
				let state_icon = path.join(state.image.clone());
				state.image = convert_icon(state_icon.to_str().unwrap().to_owned());
			}

			match state.family.clone().to_lowercase().trim() {
				"arial" => "Liberation Sans",
				"arial black" => "Archivo Black",
				"comic sans ms" => "Comic Neue",
				"courier" | "courier new" => "Courier Prime",
				"georgia" => "Tinos",
				"impact" => "Anton",
				"microsoft sans serif" | "times new roman" => "Liberation Serif",
				"tahoma" | "verdana" => "Open Sans",
				"trebuchet ms" => "Fira Sans",
				_ => continue,
			}
			.clone_into(&mut state.family);
		}
	}

	replace_actions(&mut *CATEGORIES.write().await, &plugin_uuid, manifest.category, manifest.category_icon, manifest.actions);

	if let Some(namespace) = manifest.device_namespace {
		DEVICE_NAMESPACES.write().await.insert(namespace, plugin_uuid.to_owned());
	}

	#[cfg(target_os = "windows")]
	let platform = "windows";
	#[cfg(target_os = "macos")]
	let platform = "mac";
	#[cfg(target_os = "linux")]
	let platform = "linux";

	let mut code_path = manifest.code_path;
	let mut use_wine = false;
	let mut supported = false;

	// Determine the method used to run the plugin based on its supported operating systems and the current operating system.
	for os in manifest.os {
		if os.platform == platform {
			#[cfg(target_os = "windows")]
			if manifest.code_path_windows.is_some() {
				code_path = manifest.code_path_windows.clone();
			}
			#[cfg(target_os = "macos")]
			if manifest.code_path_macos.is_some() {
				code_path = manifest.code_path_macos;
			}
			#[cfg(target_os = "linux")]
			if manifest.code_path_linux.is_some() {
				code_path = manifest.code_path_linux;
			}
			code_path = manifest.code_paths.and_then(|p| p.get(TARGET).cloned()).or(code_path);

			use_wine = false;

			supported = true;
			break;
		} else if os.platform == "windows" {
			use_wine = true;
			supported = true;
		}
	}

	if code_path.is_none() && use_wine {
		code_path = manifest.code_path_windows;
	}

	if !supported || code_path.is_none() {
		return Err(anyhow!("unsupported on platform {}", platform));
	}

	let code_path = code_path.unwrap();
	let args = [
		"-port".to_owned(),
		PORT_BASE.to_string(),
		"-pluginUUID".to_owned(),
		plugin_uuid.clone(),
		"-registerEvent".to_owned(),
		"registerPlugin".to_owned(),
		"-info".to_owned(),
	];

	if code_path.to_lowercase().ends_with(".html") || code_path.to_lowercase().ends_with(".htm") || code_path.to_lowercase().ends_with(".xhtml") {
		let url = format!("http://127.0.0.1:{}/", *PORT_BASE + 2) + path.join(code_path).to_str().unwrap();
		let window = tauri::WebviewWindowBuilder::new(APP_HANDLE.get().unwrap(), plugin_uuid.replace('.', "_"), tauri::WebviewUrl::External(url.parse()?))
			.title(manifest.name)
			.visible(false)
			.build()?;

		if fs::exists(path.join("debug")).unwrap_or(false) {
			let _ = window.show();
			window.open_devtools();
		}

		let info = info_param::make_info(plugin_uuid.to_owned(), manifest.version, false).await;
		window.eval(format!(
			r#"const opendeckInit = () => {{
				try {{
					if (document.readyState !== "complete") throw new Error("not ready");
					if (typeof connectOpenActionSocket === "function") connectOpenActionSocket({port}, "{uuid}", "{event}", `{info}`);
					else connectElgatoStreamDeckSocket({port}, "{uuid}", "{event}", `{info}`);
				}} catch (e) {{
					setTimeout(opendeckInit, 10);
				}}
			}};
			opendeckInit();
			"#,
			port = *PORT_BASE,
			uuid = plugin_uuid,
			event = "registerPlugin",
			info = serde_json::to_string(&info)?
		))?;

		INSTANCES.lock().await.insert(plugin_uuid, PluginInstance::Webview);
	} else if code_path.to_lowercase().ends_with(".js") || code_path.to_lowercase().ends_with(".mjs") || code_path.to_lowercase().ends_with(".cjs") {
		// Check for Node.js installation and version in one go.
		let command = if is_flatpak() { "flatpak-spawn" } else { "node" };
		let extra_args = if is_flatpak() { vec!["--host", "node"] } else { vec![] };
		let version = Command::new(command).args(&extra_args).arg("--version").output();
		if !version.is_ok_and(|output| is_supported_node(&String::from_utf8_lossy(&output.stdout))) {
			return Err(anyhow!("Node.js version 20.0.0 or higher is required"));
		}

		let info = info_param::make_info(plugin_uuid.to_owned(), manifest.version, true).await;
		let log_file = fs::File::create(log_dir().join("plugins").join(format!("{plugin_uuid}.log")))?;

		spawner_tx
			.send(Box::new(move || {
				let mut command = Command::new(command);
				command
					.current_dir(path)
					.args(extra_args)
					.arg(code_path)
					.args(args)
					.arg(serde_json::to_string(&info)?)
					.stdout(Stdio::from(log_file.try_clone()?))
					.stderr(Stdio::from(log_file));
				#[cfg(target_os = "linux")]
				attach_parent_death_signal(&mut command);
				#[cfg(target_os = "windows")]
				{
					use std::os::windows::process::CommandExt;
					command.creation_flags(0x08000000);
				}
				Ok((plugin_uuid, command))
			}))
			.map_err(|e| anyhow!(e.to_string()))?;
	} else if use_wine {
		let command = if is_flatpak() { "flatpak-spawn" } else { "wine" };
		let extra_args = if is_flatpak() { vec!["--host", "wine"] } else { vec![] };
		let result = Command::new(command)
			.args(&extra_args)
			.arg("--version")
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.spawn()
			.and_then(|mut child| child.wait())
			.map(|status| status.success());
		if !matches!(result, Ok(true)) {
			return Err(anyhow!("failed to detect an installation of Wine"));
		}

		let info = info_param::make_info(plugin_uuid.to_owned(), manifest.version, true).await;
		let log_file = fs::File::create(log_dir().join("plugins").join(format!("{plugin_uuid}.log")))?;

		spawner_tx
			.send(Box::new(move || {
				let mut command = Command::new(command);
				command
					.current_dir(&path)
					.args(extra_args)
					.arg(code_path)
					.args(args)
					.arg(serde_json::to_string(&info)?)
					.stdout(Stdio::from(log_file.try_clone()?))
					.stderr(Stdio::from(log_file));
				if crate::store::get_settings().value.separatewine {
					command.env("WINEPREFIX", path.join("wineprefix").to_string_lossy().to_string());
				} else {
					let _ = fs::remove_dir_all(path.join("wineprefix"));
				}
				#[cfg(target_os = "linux")]
				attach_parent_death_signal(&mut command);
				Ok((plugin_uuid, command))
			}))
			.map_err(|e| anyhow!(e.to_string()))?;
	} else {
		let info = info_param::make_info(plugin_uuid.to_owned(), manifest.version, false).await;
		let log_file = fs::File::create(log_dir().join("plugins").join(format!("{plugin_uuid}.log")))?;

		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			let executable_path = path.join(&code_path);
			let permissions = fs::metadata(&executable_path)?.permissions();
			if permissions.mode() & 0o111 == 0 {
				fs::set_permissions(executable_path, fs::Permissions::from_mode(0o755))?;
			}
		}

		spawner_tx
			.send(Box::new(move || {
				let mut command = Command::new(path.join(code_path));
				command
					.current_dir(path)
					.args(args)
					.arg(serde_json::to_string(&info)?)
					.stdout(Stdio::from(log_file.try_clone()?))
					.stderr(Stdio::from(log_file));
				#[cfg(target_os = "linux")]
				attach_parent_death_signal(&mut command);
				#[cfg(target_os = "windows")]
				{
					use std::os::windows::process::CommandExt;
					command.creation_flags(0x08000000);
				}
				Ok((plugin_uuid, command))
			}))
			.map_err(|e| anyhow!(e.to_string()))?;
	}

	if let Some(applications) = manifest.applications_to_monitor
		&& let Some(applications) = applications.get(platform)
	{
		crate::application_watcher::start_monitoring(&plugin_uuid_2, applications).await;
	}

	Ok(())
}

/// Stop a plugin if it is running, and forget everything that was meant for it.
pub async fn deactivate_plugin(app: &AppHandle, uuid: &str) -> Result<(), anyhow::Error> {
	{
		let mut namespaces = DEVICE_NAMESPACES.write().await;
		if let Some((namespace, _)) = namespaces.clone().iter().find(|(_, plugin)| uuid == **plugin) {
			namespaces.remove(namespace);
			drop(namespaces);
			let devices = crate::shared::DEVICES.iter().map(|v| v.key().to_owned()).filter(|id| &id[..2] == namespace).collect::<Vec<_>>();
			for device in devices {
				crate::events::inbound::devices::deregister_device("", crate::events::inbound::PayloadEvent { payload: device }).await?;
			}
			crate::events::frontend::update_devices().await;
		}
	}

	crate::application_watcher::stop_monitoring(uuid).await;

	if let Some(instance) = INSTANCES.lock().await.remove(uuid) {
		match instance {
			PluginInstance::Webview => {
				if let Some(window) = app.get_webview_window(&uuid.replace('.', "_")) {
					window.close()?;
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			}
			PluginInstance::Process(mut child) => {
				child.kill()?;
				child.wait()?;
			}
		}
	}
	crate::events::forget_plugin(uuid);
	Ok(())
}

#[cfg(windows)]
pub async fn deactivate_plugins() {
	let uuids = {
		let instances = INSTANCES.lock().await;
		instances.keys().cloned().collect::<Vec<_>>()
	};

	let app = APP_HANDLE.get().unwrap();
	for uuid in uuids {
		let _ = deactivate_plugin(app, &uuid).await;
	}
}

/// Resolve an entry of the plugins directory to the plugin folder it refers to, following a symlink relative to the plugins directory.
/// Returns `Ok(None)` if the entry is not a directory, and an error if it or its symlink target cannot be read.
pub fn resolve_plugin_entry(entry: &path::Path) -> std::io::Result<Option<path::PathBuf>> {
	let path = if fs::symlink_metadata(entry)?.is_symlink() {
		entry.parent().unwrap_or_else(|| path::Path::new(".")).join(fs::read_link(entry)?)
	} else {
		entry.to_owned()
	};
	Ok(fs::metadata(&path)?.is_dir().then_some(path))
}

/// Initialise plugins from the plugins directory.
pub fn initialise_plugins() {
	tokio::spawn(init_websocket_server());
	// It blocks while it waits for requests, so it must not take a thread away from the runtime.
	let runtime = tokio::runtime::Handle::current();
	std::thread::spawn(move || runtime.block_on(webserver::init_webserver(config_dir())));

	let plugin_dir = config_dir().join("plugins");
	let _ = fs::create_dir_all(&plugin_dir);
	let _ = fs::create_dir_all(log_dir().join("plugins"));

	if let Ok(Ok(entries)) = APP_HANDLE.get().unwrap().path().resolve("plugins", tauri::path::BaseDirectory::Resource).map(fs::read_dir) {
		for entry in entries.flatten() {
			if let Err(error) = (|| -> Result<(), anyhow::Error> {
				let builtin_manifest = fs::read(entry.path().join("manifest.json"))?;
				let builtin_version = semver::Version::parse(&serde_json::from_slice::<manifest::PluginManifest>(&builtin_manifest)?.version)?;
				let existing_path = plugin_dir.join(entry.file_name());
				if (|| -> Result<(), anyhow::Error> {
					let existing_manifest = fs::read(existing_path.join("manifest.json"))?;
					let existing_version = semver::Version::parse(&serde_json::from_slice::<manifest::PluginManifest>(&existing_manifest)?.version)?;
					if existing_version < builtin_version {
						Err(anyhow::anyhow!("builtin version is newer than existing version"))
					} else if existing_version == builtin_version && existing_manifest != builtin_manifest {
						// Builds between two releases share a version number.
						Err(anyhow::anyhow!("builtin plugin differs from existing plugin"))
					} else {
						Ok(())
					}
				})()
				.is_err()
				{
					if existing_path.exists() {
						fs::rename(&existing_path, existing_path.with_extension("old"))?;
					}
					if crate::shared::copy_dir(entry.path(), &existing_path).is_err() && existing_path.with_extension("old").exists() {
						fs::rename(existing_path.with_extension("old"), &existing_path)?;
					}
					let _ = fs::remove_dir_all(existing_path.with_extension("old"));
				}
				Ok(())
			})() {
				error!("Failed to upgrade builtin plugin {}: {}", entry.file_name().to_string_lossy(), error);
			}
		}
	}

	let (tx, rx) = mpsc::channel::<SpawnRequest>();
	APP_HANDLE.get().unwrap().manage(tx.clone());

	// Use a dedicated spawner thread so that plugin processes don't die due to PR_SET_PDEATHSIG when the parent Tokio worker exits
	std::thread::spawn(|| {
		for f in rx {
			match f() {
				Ok((plugin_uuid, mut command)) => match command.spawn() {
					Ok(child) => {
						INSTANCES.blocking_lock().insert(plugin_uuid, PluginInstance::Process(child));
					}
					Err(error) => warn!("Failed to initialise plugin {}: {}", plugin_uuid, error),
				},
				Err(error) => warn!("Failed to initialise plugin: {}", error),
			}
		}
	});

	// Iterate through all directory entries in the plugins folder and initialise them as plugins if appropriate
	match fs::read_dir(&plugin_dir) {
		Ok(entries) => {
			for entry in entries {
				match entry.map(|entry| resolve_plugin_entry(&entry.path())) {
					Ok(Ok(Some(path))) => {
						let spawner_tx = tx.clone();
						tokio::spawn(async move {
							if let Err(error) = initialise_plugin(path.clone(), spawner_tx).await {
								warn!("Failed to initialise plugin at {}: {:#}", path.display(), error);
							}
						});
					}
					Ok(Ok(None)) => {}
					Ok(Err(error)) | Err(error) => warn!("Failed to read entry of plugins directory: {}", error),
				}
			}
		}
		Err(error) => error!("Failed to read plugins directory at {}: {}", plugin_dir.display(), error),
	}

	// On macOS, hidden WKWebView windows suspend JavaScript after ~7s.
	// Periodically eval a no-op to keep them alive.
	#[cfg(target_os = "macos")]
	tokio::spawn(async {
		use tauri::Manager;
		let app = APP_HANDLE.get().unwrap();
		loop {
			tokio::time::sleep(std::time::Duration::from_secs(3)).await;
			let instances = INSTANCES.lock().await;
			for (uuid, _) in instances.iter().filter(|(_, instance)| matches!(instance, PluginInstance::Webview)) {
				if let Some(window) = app.get_webview_window(&uuid.replace('.', "_")) {
					let _ = window.eval("void(0);");
				}
			}
		}
	});
}

/// Start the WebSocket server that plugins communicate with.
async fn init_websocket_server() {
	let listener = match TcpListener::bind(format!("127.0.0.1:{}", *PORT_BASE)).await {
		Ok(listener) => listener,
		Err(error) => {
			error!("Failed to bind plugin WebSocket server to socket: {}", error);
			return;
		}
	};

	#[cfg(windows)]
	{
		use std::os::windows::io::AsRawSocket;
		use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

		unsafe { SetHandleInformation(listener.as_raw_socket() as _, HANDLE_FLAG_INHERIT, 0) };
	}

	while let Ok((stream, _)) = listener.accept().await {
		tokio::spawn(accept_connection(stream));
	}
}

/// Handle incoming data from a WebSocket connection.
async fn accept_connection(stream: TcpStream) {
	// Give up on clients that connect but never finish the handshake or never send a first message.
	const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

	let mut socket = match tokio::time::timeout(TIMEOUT, tokio_tungstenite::accept_async(stream)).await {
		Ok(Ok(socket)) => socket,
		Ok(Err(error)) => {
			warn!("Failed to complete WebSocket handshake: {}", error);
			return;
		}
		Err(_) => {
			warn!("Timed out waiting for WebSocket handshake");
			return;
		}
	};

	let Ok(Some(Ok(register_event))) = tokio::time::timeout(TIMEOUT, socket.next()).await else {
		return;
	};
	let Ok(text) = register_event.clone().into_text() else {
		return;
	};
	match serde_json::from_str(&text) {
		Ok(event) => crate::events::register_plugin(event, socket).await,
		Err(_) => {
			let _ = crate::events::inbound::process_incoming_message(Ok(register_event), "", false).await;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn actions(plugin: &str, uuids: &[&str]) -> Vec<Action> {
		uuids
			.iter()
			.map(|uuid| serde_json::from_value(serde_json::json!({ "name": "", "uuid": uuid, "plugin": plugin, "states": [] })).unwrap())
			.collect()
	}

	fn uuids(categories: &HashMap<String, Category>, name: &str) -> Vec<String> {
		categories.get(name).into_iter().flat_map(|category| &category.actions).map(|action| action.uuid.clone()).collect()
	}

	#[test]
	fn reloaded_plugins_keep_their_place() {
		let mut categories = HashMap::new();
		for (plugin, uuid) in [("a", "a.1"), ("b", "b.1"), ("c", "c.1")] {
			replace_actions(&mut categories, plugin, "Tools".to_owned(), None, actions(plugin, &[uuid]));
		}
		replace_actions(&mut categories, "b", "Tools".to_owned(), None, actions("b", &["b.1", "b.2"]));
		assert_eq!(uuids(&categories, "Tools"), ["a.1", "b.1", "b.2", "c.1"]);
	}

	#[test]
	fn actions_that_a_plugin_no_longer_has_are_removed() {
		let mut categories = HashMap::new();
		replace_actions(&mut categories, "a", "Old".to_owned(), None, actions("a", &["a.1", "a.2"]));
		replace_actions(&mut categories, "b", "New".to_owned(), None, actions("b", &["b.1"]));
		replace_actions(&mut categories, "a", "New".to_owned(), None, actions("a", &["a.2"]));
		assert!(!categories.contains_key("Old"));
		assert_eq!(uuids(&categories, "New"), ["b.1", "a.2"]);

		replace_actions(&mut categories, "a", String::new(), None, vec![]);
		assert_eq!(uuids(&categories, "New"), ["b.1"]);
		assert_eq!(categories.len(), 1);
	}

	#[test]
	fn old_versions_of_node_are_refused() {
		for (version, expected) in [("v20.0.0\n", true), ("v24.1.0", true), ("v100.0.0", true), ("v8.17.0", false), ("v18.20.4", false), ("", false)] {
			assert_eq!(is_supported_node(version), expected, "{version}");
		}
	}
}
