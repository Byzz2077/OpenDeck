use crate::events::inbound;
use crate::outages::{Attempt, READ_DELAY, ReadFailures};
use crate::shared::Context;

use std::future::Future;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use dashmap::DashMap;
use elgato_streamdeck::{
	AsyncStreamDeck, DeviceStateUpdate, StreamDeckError,
	images::{ImageRect, convert_image_async, convert_image_with_format_async},
	info::{ImageRotation, Kind},
};
use image::{DynamicImage, GenericImageView as _, imageops::FilterType};
use tokio::sync::RwLock;

static ELGATO_DEVICES: LazyLock<DashMap<String, AsyncStreamDeck>> = LazyLock::new(DashMap::new);
static HIDAPI: LazyLock<RwLock<Option<Arc<hidapi::HidApi>>>> = LazyLock::new(|| RwLock::new(None));

/// A handle to a connected device. The map is not locked while it is used, as sending can take a while.
fn connected(id: &str) -> Option<AsyncStreamDeck> {
	ELGATO_DEVICES.get(id).map(|device| device.clone())
}

/// Extract the average colour from an image.
fn extract_average_colour(img: &DynamicImage) -> (u8, u8, u8) {
	let (r_sum, g_sum, b_sum) = img
		.pixels()
		.fold((0u64, 0u64, 0u64), |(r, g, b), (_, _, pixel)| (r + pixel[0] as u64, g + pixel[1] as u64, b + pixel[2] as u64));
	let count = (img.width() * img.height()).max(1) as u64;
	((r_sum / count) as u8, (g_sum / count) as u8, (b_sum / count) as u8)
}

/// Send something to a device, if it is connected. If that fails, everything is sent again as soon as that is possible.
async fn send<F>(id: &str, send: impl FnOnce(AsyncStreamDeck) -> F) -> Result<(), anyhow::Error>
where
	F: Future<Output = Result<(), anyhow::Error>>,
{
	if crate::outages::is_out(id) {
		return Ok(());
	}
	// Pedals have nothing that could be shown.
	let Some(device) = connected(id).filter(|device| device.kind().is_visual()) else { return Ok(()) };
	match send(device).await {
		Err(error) if matches!(error.downcast_ref(), Some(StreamDeckError::HidError(_))) => {
			// All keys notice it at the same time, but it is only handled once.
			if let Some(delay) = crate::outages::start(id) {
				log::warn!("Failed to send to {id}, trying again: {error}");
				start_resending(id.to_owned(), delay);
			}
			Ok(())
		}
		result => result,
	}
}

/// Try to send the images that could not be sent, which the library has kept.
async fn flush(id: &str) -> Attempt {
	match connected(id) {
		Some(device) if device.flush().await.is_ok() => Attempt::Succeeded,
		Some(_) => Attempt::Failed,
		None => Attempt::Gone,
	}
}

fn start_resending(id: String, delay: Duration) {
	tokio::spawn(async move {
		let start = Instant::now();
		if !crate::outages::wait_until_over(&id, delay, || flush(&id)).await {
			return;
		}
		log::info!("{id} accepts images again after {} ms", start.elapsed().as_millis());

		// Anything may have been lost or skipped in the meantime.
		if let Err(error) = crate::device_sleep::apply_brightness(&id).await {
			log::warn!("Failed to set the brightness of {id} again: {error}");
		}
		if let Err(error) = crate::events::frontend::profiles::show_selected_profile(&id).await {
			log::warn!("Failed to show the images of {id} again: {error}");
		}
	});
}

/// Show an image in a slot, or clear it.
pub async fn show(context: &Context, image: Option<DynamicImage>) -> Result<(), anyhow::Error> {
	send(&context.device, |device| async move {
		draw(&device, context, image).await?;
		device.flush().await?;
		Ok(())
	})
	.await
}

async fn draw(device: &AsyncStreamDeck, context: &Context, image: Option<DynamicImage>) -> Result<(), anyhow::Error> {
	let kind = device.kind();
	let lcd_format = || kind.lcd_image_format().context("the device has no LCD");
	match context.controller.as_str() {
		"Encoder" => {
			let image = image.unwrap_or_else(|| DynamicImage::new_rgb8(200, 100));
			let image = match lcd_format()?.rotation {
				ImageRotation::Rot0 => image,
				ImageRotation::Rot90 => image.rotate90(),
				ImageRotation::Rot180 => image.rotate180(),
				ImageRotation::Rot270 => image.rotate270(),
			};
			device.write_lcd(context.position as u16 * 200, 0, &ImageRect::from_image_async(image)?).await?;
		}
		"Infobar" => {
			let image = match image {
				Some(image) => image.resize_exact(248, 58, FilterType::Lanczos3),
				None => DynamicImage::new_rgb8(248, 58),
			};
			device.write_lcd_fill(&convert_image_with_format_async(lcd_format()?, image)?).await?;
		}
		_ => match context.position.checked_sub(kind.key_count()) {
			Some(touchpoint) => {
				let (r, g, b) = image.map_or((0, 0, 0), |image| extract_average_colour(&image));
				device.set_touchpoint_color(touchpoint, r, g, b).await?;
			}
			None => match image {
				Some(image) => device.set_button_image(context.position, image).await?,
				None => device.clear_button_image(context.position).await?,
			},
		},
	}
	Ok(())
}

/// Convert an image to the format that the keys of a device expect, if it is connected.
pub fn encode_key(id: &str, image: DynamicImage) -> Result<Option<Vec<u8>>, anyhow::Error> {
	Ok(connected(id).map(|device| convert_image_async(device.kind(), image)).transpose()?)
}

/// Show an image on a key that has been converted before.
pub async fn show_encoded(context: &Context, image: &[u8]) -> Result<(), anyhow::Error> {
	send(&context.device, |device| async move {
		device.write_image(context.position, image).await?;
		device.flush().await?;
		Ok(())
	})
	.await
}

/// Width and height of the images that the keys of a device show.
pub fn key_size(id: &str) -> Option<u32> {
	let size = connected(id)?.kind().key_image_format().size;
	(size.0 > 0 && size.0 == size.1).then_some(size.0 as u32)
}

/// Clear all touchpoint LEDs on a device by setting them to black.
async fn clear_all_touchpoints(device: &AsyncStreamDeck) {
	for i in 0..device.kind().touchpoint_count() {
		let _ = device.set_touchpoint_color(i, 0, 0, 0).await;
	}
}

pub async fn clear_screen(id: &str) -> Result<(), anyhow::Error> {
	send(id, |device| async move {
		device.clear_all_button_images().await?;
		if let Some(lcd_format) = device.kind().lcd_image_format() {
			let (width, height) = lcd_format.size;
			let image = DynamicImage::new_rgb8(width as u32, height as u32);
			device.write_lcd_fill(&convert_image_with_format_async(lcd_format, image)?).await?;
		}
		clear_all_touchpoints(&device).await;
		device.flush().await?;
		Ok(())
	})
	.await
}

pub async fn set_brightness(id: &str, brightness: u8) -> Result<(), anyhow::Error> {
	send(id, |device| async move {
		device.set_brightness(brightness.clamp(0, 100)).await?;
		device.flush().await?;
		Ok(())
	})
	.await
}

fn all_connected() -> Vec<(String, AsyncStreamDeck)> {
	ELGATO_DEVICES.iter().map(|entry| (entry.key().clone(), entry.value().clone())).collect()
}

pub async fn reset_devices() {
	for (_, device) in all_connected() {
		let _ = device.reset().await;
		let _ = device.flush().await;
	}
}

/// Wake up certain kinds of devices that do not wake themselves after the computer resumes from sleep.
pub async fn wake_deeply_sleeping_devices() {
	for (id, device) in all_connected() {
		if device.kind() == Kind::Plus
			&& let Err(error) = crate::device_sleep::apply_brightness(&id).await
		{
			log::warn!("Failed to wake {id}: {error}");
		}
	}
}

/// Use a device until it is unplugged.
async fn run(device: AsyncStreamDeck, device_id: String) {
	if ELGATO_DEVICES.contains_key(&device_id) {
		return;
	}
	ELGATO_DEVICES.insert(device_id.clone(), device.clone());

	match register(&device, &device_id).await {
		Ok(()) => {
			read_input(&device, &device_id).await;
			log::info!("{device_id} was unplugged");
		}
		// It is tried again the next time that devices are looked for.
		Err(error) => log::warn!("Failed to register {device_id}: {error}"),
	}

	ELGATO_DEVICES.remove(&device_id);
	if let Err(error) = inbound::devices::deregister_device("", inbound::PayloadEvent { payload: device_id }).await {
		log::warn!("Failed to deregister a device: {error}");
	}
}

async fn register(device: &AsyncStreamDeck, device_id: &str) -> Result<(), anyhow::Error> {
	let kind = device.kind();
	let device_type = match kind {
		Kind::Original | Kind::OriginalV2 | Kind::Mk2 | Kind::Mk2Scissor | Kind::Mk2Module | Kind::Mk2ModuleScissor => 0,
		Kind::Mini | Kind::MiniMk2 | Kind::MiniDiscord | Kind::MiniMk2Module => 1,
		Kind::Xl | Kind::XlV2 | Kind::XlV2Module => 2,
		Kind::Pedal => 5,
		Kind::Plus => 7,
		Kind::Neo => 9,
		Kind::PlusXl => 13,
	};
	let info = crate::shared::DeviceInfo {
		id: device_id.to_owned(),
		plugin: String::new(),
		name: device.product().await?,
		rows: kind.row_count(),
		columns: kind.column_count(),
		encoders: kind.encoder_count(),
		touchpoints: kind.touchpoint_count(),
		infobars: if kind == Kind::Neo { 1 } else { 0 },
		r#type: device_type,
	};
	if let Err(error) = clear_screen(device_id).await {
		log::warn!("Failed to clear {device_id}: {error}");
	}
	inbound::devices::register_device("", inbound::PayloadEvent { payload: info }).await
}

/// Handle what is pressed on a device until it is unplugged.
async fn read_input(device: &AsyncStreamDeck, device_id: &str) {
	let kind = device.kind();
	let reader = device.get_reader();
	let press = |position| inbound::PayloadEvent {
		payload: inbound::devices::PressPayload {
			device: device_id.to_owned(),
			position,
		},
	};
	let encoder = |position, ticks: i8| inbound::PayloadEvent {
		payload: inbound::devices::TicksPayload {
			device: device_id.to_owned(),
			position,
			ticks: ticks.into(),
		},
	};
	let has_touchscreen = matches!(kind, Kind::Plus | Kind::PlusXl);
	let touchscreen_press = |x: u16, y, hold| inbound::PayloadEvent {
		payload: inbound::devices::TouchscreenPressPayload {
			device: device_id.to_owned(),
			position: (x / 200) as u8,
			x: x % 200,
			y,
			hold,
		},
	};
	let mut failures = ReadFailures::default();
	loop {
		let updates = match reader.read(100.0).await {
			Ok(updates) => updates,
			Err(error) => {
				if failures.add(Instant::now()) {
					return;
				}
				if failures.is_first() {
					log::warn!("Failed to read from {device_id}, trying again: {error}");
				}
				tokio::time::sleep(READ_DELAY).await;
				continue;
			}
		};
		for update in updates {
			match match update {
				DeviceStateUpdate::ButtonDown(key) => inbound::devices::key_down(press(key)).await,
				DeviceStateUpdate::ButtonUp(key) => inbound::devices::key_up(press(key)).await,
				DeviceStateUpdate::TouchPointDown(point) => inbound::devices::key_down(press(kind.key_count() + point)).await,
				DeviceStateUpdate::TouchPointUp(point) => inbound::devices::key_up(press(kind.key_count() + point)).await,
				DeviceStateUpdate::EncoderTwist(dial, ticks) => inbound::devices::encoder_change(encoder(dial, ticks)).await,
				DeviceStateUpdate::EncoderDown(dial) => inbound::devices::encoder_down(press(dial)).await,
				DeviceStateUpdate::EncoderUp(dial) => inbound::devices::encoder_up(press(dial)).await,
				DeviceStateUpdate::TouchScreenPress(x, y) if has_touchscreen => inbound::devices::touchscreen_press(touchscreen_press(x, y, false)).await,
				DeviceStateUpdate::TouchScreenLongPress(x, y) if has_touchscreen => inbound::devices::touchscreen_press(touchscreen_press(x, y, true)).await,
				_ => Ok(()),
			} {
				Ok(_) => (),
				Err(error) => log::warn!("Failed to process device event {update:?}: {error}"),
			}
		}
	}
}

/// Attempt to initialise all connected devices.
pub async fn initialise_devices() {
	if crate::store::get_settings().value.disableelgato {
		crate::plugins::DEVICE_NAMESPACES
			.write()
			.await
			.insert("sd".to_owned(), "opendeck_alternative_elgato_implementation".to_owned());
		return;
	} else {
		crate::plugins::DEVICE_NAMESPACES.write().await.remove("sd");
	}

	// Iterate through detected Elgato devices and attempt to register them.
	let current = HIDAPI.read().await.as_ref().cloned();
	let hid = match current {
		Some(arc) => arc,
		None => match elgato_streamdeck::new_hidapi() {
			Ok(hid) => {
				let arc = Arc::new(hid);
				HIDAPI.write().await.replace(arc.clone());
				arc
			}
			Err(error) => {
				log::warn!("Failed to initialise hidapi: {error}");
				return;
			}
		},
	};
	for (kind, serial) in elgato_streamdeck::asynchronous::list_devices_async(&hid) {
		let device_id = format!("sd-{serial}");
		if ELGATO_DEVICES.contains_key(&device_id) {
			continue;
		}
		match AsyncStreamDeck::connect(&hid, kind, &serial) {
			Ok(device) => {
				// Windows aborts a transfer when the thread that has started it ends. One that waits for input can take hours, and the
				// threads of the runtime do not last that long.
				let runtime = tokio::runtime::Handle::current();
				let thread = std::thread::Builder::new().name("device".to_owned()).spawn(move || runtime.block_on(run(device, device_id)));
				if let Err(error) = thread {
					log::warn!("Failed to start reading from Elgato device: {error}");
				}
			}
			Err(error) => log::warn!("Failed to connect to Elgato device: {error}"),
		}
	}
}
