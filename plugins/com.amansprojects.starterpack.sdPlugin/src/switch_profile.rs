//! Non-spec OpenDeck-specific protocols are used in this file.
//! The settings of this action are edited in the app itself, by ProfileSwitchEditor.svelte.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use openaction::*;

use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

const HOLD_DURATION: Duration = Duration::from_millis(500);

/// Keys that are currently pressed and have a profile to open when held.
static PRESSED: LazyLock<Mutex<HashMap<InstanceId, JoinHandle<()>>>> =
	LazyLock::new(Mutex::default);

#[derive(Serialize)]
struct SwitchProfileEvent {
	event: &'static str,
	device: String,
	profile: String,
	/// Shows a warning if the profile does not exist.
	context: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct SwitchProfileSettings {
	device: Option<String>,
	profile: Option<String>,
	hold: Option<String>,
	anticlockwise: Option<String>,
	clockwise: Option<String>,
}

fn switch_to(
	profile: &Option<String>,
	instance: &Instance,
	settings: &SwitchProfileSettings,
) -> SwitchProfileEvent {
	SwitchProfileEvent {
		event: "switchProfile",
		device: settings
			.device
			.as_deref()
			.unwrap_or(&instance.device_id)
			.to_owned(),
		profile: profile.as_deref().unwrap_or("Default").to_owned(),
		context: instance.instance_id.to_string(),
	}
}

/// Stops waiting for a key to be held. Returns whether it already was.
fn release(instance: &Instance) -> bool {
	let Some(timer) = PRESSED.lock().unwrap().remove(&instance.instance_id) else {
		return false;
	};
	let held = timer.is_finished();
	timer.abort();
	held
}

pub struct SwitchProfileAction;
#[async_trait]
impl Action for SwitchProfileAction {
	const UUID: &'static str = "com.amansprojects.starterpack.switchprofile";
	type Settings = SwitchProfileSettings;

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		release(instance);
		if settings.hold.is_none() || instance.is_in_multi_action {
			return Ok(());
		}

		let event = switch_to(&settings.hold, instance, settings);
		let timer = tokio::spawn(async move {
			tokio::time::sleep(HOLD_DURATION).await;
			if let Err(error) = send_arbitrary_json(event).await {
				log::error!("Failed to switch profile: {error}");
			}
		});
		PRESSED
			.lock()
			.unwrap()
			.insert(instance.instance_id.clone(), timer);
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, settings: &Self::Settings) -> OpenActionResult<()> {
		if release(instance) {
			return Ok(());
		}
		send_arbitrary_json(switch_to(&settings.profile, instance, settings)).await
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_settings: &Self::Settings,
	) -> OpenActionResult<()> {
		// The key is not released on this profile if another one is opened while it is pressed.
		release(instance);
		Ok(())
	}

	async fn dial_up(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		send_arbitrary_json(switch_to(&settings.profile, instance, settings)).await
	}

	async fn dial_rotate(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
		ticks: i16,
		_pressed: bool,
	) -> OpenActionResult<()> {
		let profile = if ticks < 0 {
			&settings.anticlockwise
		} else {
			&settings.clockwise
		};
		send_arbitrary_json(switch_to(profile, instance, settings)).await
	}
}
