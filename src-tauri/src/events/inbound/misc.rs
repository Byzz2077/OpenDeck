use super::{ContextEvent, PayloadEvent};

use crate::store::profiles::is_hidden_profile;

use tauri::{Emitter, Manager};

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct OpenUrlEvent {
	pub url: String,
}

pub async fn open_url(event: PayloadEvent<OpenUrlEvent>) -> Result<(), anyhow::Error> {
	log::debug!("Opening URL {}", event.payload.url);
	open::that_detached(event.payload.url)?;
	Ok(())
}

#[derive(Deserialize)]
pub struct LogMessageEvent {
	pub message: String,
}

pub async fn log_message(uuid: Option<&str>, mut event: PayloadEvent<LogMessageEvent>) -> Result<(), anyhow::Error> {
	if let Some(uuid) = uuid
		&& let Ok(manifest) = crate::plugins::manifest::read_manifest(&crate::shared::config_dir().join("plugins").join(uuid))
	{
		event.payload.message = format!("[{}] {}", manifest.name, event.payload.message);
	}
	log::info!("{}", event.payload.message.trim());
	Ok(())
}

pub async fn show_alert(event: ContextEvent) -> Result<(), anyhow::Error> {
	let app = crate::APP_HANDLE.get().unwrap();
	app.get_webview_window("main").unwrap().emit("show_alert", event.context)?;
	Ok(())
}

pub async fn show_ok(event: ContextEvent) -> Result<(), anyhow::Error> {
	let app = crate::APP_HANDLE.get().unwrap();
	app.get_webview_window("main").unwrap().emit("show_ok", event.context)?;
	Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SwitchProfileEvent {
	device: String,
	profile: String,
	/// The instance that this was sent for. It shows a warning if the profile does not exist.
	#[serde(default, skip_serializing)]
	context: Option<crate::shared::ActionContext>,
}

pub async fn switch_profile(mut event: SwitchProfileEvent) -> Result<(), anyhow::Error> {
	let mut device_stores = crate::store::profiles::DEVICE_STORES.write().await;
	let selected = device_stores.get_selected_profile(&event.device);
	if let Ok(selected) = selected
		&& let Some(profile) = crate::assistant::drafts::resolve_link(&event.device, &selected, &event.profile)
	{
		event.profile = profile;
	} else if !is_hidden_profile(&event.profile) {
		let Some(profile) = device_stores.get_profiles(&event.device)?.find(&event.profile).map(str::to_owned) else {
			log::warn!("There is no profile {} to switch to", event.profile);
			return match event.context {
				Some(context) => show_alert(ContextEvent { context }).await,
				None => Ok(()),
			};
		};
		event.profile = profile;
	}
	drop(device_stores);
	let app_handle = crate::APP_HANDLE.get().unwrap();
	app_handle.get_webview_window("main").unwrap().emit("switch_profile", event)?;
	Ok(())
}

#[derive(Deserialize)]
pub struct SwitchPageEvent {
	device: String,
	/// How many pages further it goes, or back if it is negative.
	offset: i32,
}

pub async fn switch_page(event: SwitchPageEvent) -> Result<(), anyhow::Error> {
	let mut device_stores = crate::store::profiles::DEVICE_STORES.write().await;
	let selected = device_stores.get_selected_profile(&event.device)?;
	// A page that a draft is tried in has another ID.
	let current = crate::assistant::drafts::draft_target(&selected).unwrap_or(selected);
	let page = device_stores.get_profiles(&event.device)?.neighbour(&current, event.offset).map(str::to_owned);
	drop(device_stores);
	match page {
		Some(profile) => {
			switch_profile(SwitchProfileEvent {
				device: event.device,
				profile,
				context: None,
			})
			.await
		}
		None => Ok(()),
	}
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DeviceBrightnessEvent {
	action: String,
	value: u8,
}

pub async fn device_brightness(event: DeviceBrightnessEvent) -> Result<(), anyhow::Error> {
	let app_handle = crate::APP_HANDLE.get().unwrap();
	app_handle.get_webview_window("main").unwrap().emit("device_brightness", event)?;
	Ok(())
}
