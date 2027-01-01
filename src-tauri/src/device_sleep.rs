use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::{Duration, Instant};

use dashmap::DashMap;
use tokio::sync::Mutex;

static SLEEP_TIMEOUT_MINUTES: AtomicU16 = AtomicU16::new(0);
static LAST_ACTIVITY: LazyLock<DashMap<String, Instant>> = LazyLock::new(DashMap::new);

static SLEEP_WHEN_COMPUTER_LOCKED: AtomicBool = AtomicBool::new(false);
static COMPUTER_LOCKED: AtomicBool = AtomicBool::new(false);

static SLEEPING_DEVICES: LazyLock<DashMap<String, ()>> = LazyLock::new(DashMap::new);

pub fn is_device_sleeping(device: &str) -> bool {
	SLEEPING_DEVICES.contains_key(device)
}

/// Set the brightness that a device should have at the moment.
pub async fn apply_brightness(device: &str) -> Result<(), anyhow::Error> {
	// Without this, a device that falls asleep and wakes up at the same time could get both values in the wrong order.
	static APPLYING: Mutex<()> = Mutex::const_new(());
	let _guard = APPLYING.lock().await;
	let brightness = if is_device_sleeping(device) { 0 } else { crate::store::get_settings().value.brightness };
	crate::events::outbound::devices::send_brightness(device, brightness).await
}

/// Set the brightness of several devices. A problem with one of them does not affect the others.
async fn apply_brightness_to(devices: Vec<String>) {
	for device in devices {
		if let Err(error) = apply_brightness(&device).await {
			log::warn!("Failed to set the brightness of {device}: {error}");
		}
	}
}

/// Show the brightness that was just chosen in the settings, on devices that are asleep as well.
pub async fn show_new_brightness() {
	if !is_computer_lock_active() {
		wake_all().await;
	}
	apply_brightness_to(connected_devices()).await;
}

fn connected_devices() -> Vec<String> {
	crate::shared::DEVICES.iter().map(|entry| entry.id.clone()).collect()
}

fn is_computer_lock_active() -> bool {
	SLEEP_WHEN_COMPUTER_LOCKED.load(Ordering::Relaxed) && COMPUTER_LOCKED.load(Ordering::Relaxed)
}

/// Wake all devices, as if something had been pressed on each of them.
async fn wake_all() {
	let devices = SLEEPING_DEVICES.iter().map(|entry| entry.key().clone()).collect::<Vec<_>>();
	for device in &devices {
		LAST_ACTIVITY.insert(device.clone(), Instant::now());
		SLEEPING_DEVICES.remove(device);
	}
	apply_brightness_to(devices).await;
}

pub fn init_device_sleep() {
	SLEEP_TIMEOUT_MINUTES.store(crate::store::get_settings().value.sleep_timeout_minutes, Ordering::Relaxed);
	SLEEP_WHEN_COMPUTER_LOCKED.store(crate::store::get_settings().value.sleep_when_computer_locked, Ordering::Relaxed);

	tokio::spawn(async {
		loop {
			sleep_idle_devices().await;
			tokio::time::sleep(Duration::from_secs(2)).await;
		}
	});
}

pub async fn update_sleep_timeout_minutes(minutes: u16) {
	SLEEP_TIMEOUT_MINUTES.store(minutes, Ordering::Relaxed);
	if minutes == 0 && !is_computer_lock_active() {
		wake_all().await;
	}
}

/// Remember that something was pressed on a device. Returns whether that was only used to wake it.
pub async fn note_activity(device: &str) -> Result<bool, anyhow::Error> {
	if is_computer_lock_active() {
		return Ok(true);
	}

	LAST_ACTIVITY.insert(device.to_owned(), Instant::now());
	wake_device(device).await
}

pub fn deregister_device(device: &str) {
	LAST_ACTIVITY.remove(device);
	SLEEPING_DEVICES.remove(device);
}

pub async fn sleep_device(device: String) -> Result<(), anyhow::Error> {
	if !crate::shared::DEVICES.contains_key(&device) {
		anyhow::bail!("device {device} not found");
	}
	SLEEPING_DEVICES.insert(device.clone(), ());
	apply_brightness(&device).await
}

async fn sleep_idle_devices() {
	let timeout = SLEEP_TIMEOUT_MINUTES.load(Ordering::Relaxed);
	if timeout == 0 {
		return;
	}

	let idle_after = Duration::from_secs(timeout as u64 * 60);
	let idle = LAST_ACTIVITY
		.iter()
		.filter(|entry| entry.value().elapsed() >= idle_after)
		.map(|entry| entry.key().clone())
		.collect::<Vec<_>>();
	for device in idle {
		if !is_device_sleeping(&device)
			&& let Err(error) = sleep_device(device).await
		{
			log::warn!("Failed to put a device to sleep: {error}");
		}
	}
}

pub async fn wake_device(device: &str) -> Result<bool, anyhow::Error> {
	if SLEEPING_DEVICES.remove(device).is_none() {
		return Ok(false);
	}
	apply_brightness(device).await?;
	Ok(true)
}

pub async fn update_sleep_when_computer_locked(enabled: bool) {
	SLEEP_WHEN_COMPUTER_LOCKED.store(enabled, Ordering::Relaxed);
	if COMPUTER_LOCKED.load(Ordering::Relaxed) {
		if enabled {
			sleep_for_computer_lock().await;
		} else {
			wake_all().await;
		}
	}
}

pub async fn sleep_for_computer_lock() {
	COMPUTER_LOCKED.store(true, Ordering::Relaxed);
	if !SLEEP_WHEN_COMPUTER_LOCKED.load(Ordering::Relaxed) {
		return;
	}
	let devices = connected_devices();
	for device in &devices {
		SLEEPING_DEVICES.insert(device.clone(), ());
	}
	apply_brightness_to(devices).await;
}

pub async fn wake_from_computer_lock() {
	COMPUTER_LOCKED.store(false, Ordering::Relaxed);
	wake_all().await;
}

/// Set the brightness of a device that was just connected.
pub async fn register_device(device: &str) -> Result<(), anyhow::Error> {
	LAST_ACTIVITY.insert(device.to_owned(), Instant::now());
	if is_computer_lock_active() {
		SLEEPING_DEVICES.insert(device.to_owned(), ());
	}
	apply_brightness(device).await
}
