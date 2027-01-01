//! Non-spec OpenDeck-specific protocols are used in this file.
//! The app knows which profiles are connected as pages, and in which order.
//! The settings of these actions are edited in the app itself, by ProfileSwitchEditor.svelte.

use crate::hold;
use crate::switch_profile::{DEFAULT_PROFILE, SwitchProfileEvent};

use openaction::*;

use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct SwitchPageEvent<'a> {
	event: &'static str,
	device: &'a str,
	offset: i32,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct SwitchPageSettings {
	/// The profile to open when held. Empty if the user has chosen that nothing happens then.
	hold: Option<String>,
}

/// Waits for the key to be held, which opens the chosen profile, or else the given one.
fn press(instance: &Instance, settings: &SwitchPageSettings, default: Option<&str>) {
	let profile = settings.hold.as_deref().or(default);
	let event = profile
		.filter(|profile| !profile.is_empty())
		.map(|profile| SwitchProfileEvent::new(instance, &instance.device_id, profile));
	hold::press(instance, event);
}

async fn release(instance: &Instance, offset: i32) -> OpenActionResult<()> {
	if hold::release(instance) {
		return Ok(());
	}
	switch(instance, offset).await
}

async fn switch(instance: &Instance, offset: i32) -> OpenActionResult<()> {
	send_arbitrary_json(SwitchPageEvent {
		event: "switchPage",
		device: &instance.device_id,
		offset,
	})
	.await
}

pub struct NextPageAction;
#[async_trait]
impl Action for NextPageAction {
	const UUID: &'static str = "com.amansprojects.starterpack.nextpage";
	type Settings = SwitchPageSettings;

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		press(instance, settings, None);
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		release(instance, 1).await
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		hold::release(instance);
		Ok(())
	}

	async fn dial_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		switch(instance, 1).await
	}

	async fn dial_rotate(
		&self,
		instance: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_pressed: bool,
	) -> OpenActionResult<()> {
		switch(instance, ticks.signum().into()).await
	}
}

pub struct PreviousPageAction;
#[async_trait]
impl Action for PreviousPageAction {
	const UUID: &'static str = "com.amansprojects.starterpack.previouspage";
	type Settings = SwitchPageSettings;

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		press(instance, settings, Some(DEFAULT_PROFILE));
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		release(instance, -1).await
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_: &Self::Settings,
	) -> OpenActionResult<()> {
		hold::release(instance);
		Ok(())
	}

	async fn dial_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		switch(instance, -1).await
	}

	async fn dial_rotate(
		&self,
		instance: &Instance,
		_: &Self::Settings,
		ticks: i16,
		_pressed: bool,
	) -> OpenActionResult<()> {
		switch(instance, ticks.signum().into()).await
	}
}
