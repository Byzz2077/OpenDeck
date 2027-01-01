//! Keys that do something else when they are held.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use openaction::*;

use serde::Serialize;
use tokio::task::JoinHandle;

const HOLD_DURATION: Duration = Duration::from_millis(500);

/// Keys that are currently pressed and do something else when held.
static PRESSED: LazyLock<Mutex<HashMap<InstanceId, JoinHandle<()>>>> =
	LazyLock::new(Mutex::default);

/// Sends an event once a key has been held for long enough. Steps of a multi action can not be held.
pub fn press(instance: &Instance, event: Option<impl Serialize + Send + 'static>) {
	release(instance);
	let Some(event) = event.filter(|_| !instance.is_in_multi_action) else {
		return;
	};
	let timer = tokio::spawn(async move {
		tokio::time::sleep(HOLD_DURATION).await;
		if let Err(error) = send_arbitrary_json(event).await {
			log::error!("Failed to run what a key does when held: {error}");
		}
	});
	PRESSED
		.lock()
		.unwrap()
		.insert(instance.instance_id.clone(), timer);
}

/// Stops waiting for a key to be held. Returns whether it already was.
///
/// This is also needed when a key disappears, as it is not released if another profile is opened while it is pressed.
pub fn release(instance: &Instance) -> bool {
	let Some(timer) = PRESSED.lock().unwrap().remove(&instance.instance_id) else {
		return false;
	};
	let held = timer.is_finished();
	timer.abort();
	held
}
