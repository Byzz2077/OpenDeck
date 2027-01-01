//! Non-spec OpenDeck-specific protocols are used in this file.
//! The settings of this action are edited in the app itself, by ProfileSwitchEditor.svelte.

use crate::hold;

use openaction::*;

use serde::{Deserialize, Serialize};

/// The profile that is opened until another one is chosen.
pub const DEFAULT_PROFILE: &str = "Default";

#[derive(Serialize)]
pub struct SwitchProfileEvent {
	event: &'static str,
	device: String,
	profile: String,
	/// Shows a warning if the profile does not exist.
	context: String,
}

impl SwitchProfileEvent {
	pub fn new(instance: &Instance, device: &str, profile: &str) -> Self {
		Self {
			event: "switchProfile",
			device: device.to_owned(),
			profile: profile.to_owned(),
			context: instance.instance_id.to_string(),
		}
	}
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
	SwitchProfileEvent::new(
		instance,
		settings.device.as_deref().unwrap_or(&instance.device_id),
		profile.as_deref().unwrap_or(DEFAULT_PROFILE),
	)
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
		let held = settings.hold.is_some();
		hold::press(
			instance,
			held.then(|| switch_to(&settings.hold, instance, settings)),
		);
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, settings: &Self::Settings) -> OpenActionResult<()> {
		if hold::release(instance) {
			return Ok(());
		}
		send_arbitrary_json(switch_to(&settings.profile, instance, settings)).await
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_settings: &Self::Settings,
	) -> OpenActionResult<()> {
		hold::release(instance);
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
