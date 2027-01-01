//! Non-spec OpenDeck-specific protocols are used in this file.
//! The app knows which profiles are connected as pages, and in which order.

use openaction::*;

use serde::Serialize;

#[derive(Serialize)]
struct SwitchPageEvent<'a> {
	event: &'static str,
	device: &'a str,
	offset: i32,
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
	type Settings = ();

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		switch(instance, 1).await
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
	type Settings = ();

	async fn key_up(&self, instance: &Instance, _: &Self::Settings) -> OpenActionResult<()> {
		switch(instance, -1).await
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
