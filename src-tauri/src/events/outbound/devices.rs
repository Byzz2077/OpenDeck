use super::{send_to_all_plugins, send_to_plugin};

use crate::animated_pictures::SIZE;
use crate::encoder_layouts::generate_encoder_image;
use crate::plugins::{DEVICE_NAMESPACES, info_param::DeviceInfo};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::Serialize;
use std::io::Cursor;

#[derive(Serialize)]
#[allow(non_snake_case)]
struct DeviceDidConnectEvent {
	event: &'static str,
	device: String,
	deviceInfo: DeviceInfo,
}

pub async fn device_did_connect(id: &str, info: DeviceInfo) -> Result<(), anyhow::Error> {
	send_to_all_plugins(&DeviceDidConnectEvent {
		event: "deviceDidConnect",
		device: id.to_owned(),
		deviceInfo: info,
	})
	.await
}

#[derive(Serialize)]
struct DeviceDidDisconnectEvent {
	event: &'static str,
	device: String,
}

pub async fn device_did_disconnect(id: &str) -> Result<(), anyhow::Error> {
	send_to_all_plugins(&DeviceDidDisconnectEvent {
		event: "deviceDidDisconnect",
		device: id.to_owned(),
	})
	.await
}

#[derive(Serialize)]
struct SetImageEvent {
	event: &'static str,
	device: String,
	controller: Option<String>,
	position: Option<u8>,
	image: Option<String>,
}

/// Sends an image to a device. Use `animations::show` to replace what a slot shows.
pub async fn send_image(context: &crate::shared::Context, image: Option<String>) -> Result<(), anyhow::Error> {
	if let Some(plugin) = DEVICE_NAMESPACES.read().await.get(&context.device[..2]) {
		let image = match (context.controller.as_str(), image) {
			("Encoder", Some(img)) => Some(to_encoder_jpeg_data_uri(context, &img).await?),
			(_, img) => img,
		};

		send_to_plugin(
			plugin,
			&SetImageEvent {
				event: "setImage",
				device: context.device.clone(),
				controller: Some(context.controller.clone()),
				position: Some(context.position),
				image,
			},
		)
		.await?;
	} else if context.device.starts_with("sd-") {
		crate::elgato::update_image(context, image.as_deref()).await?;
	}

	Ok(())
}

/// Width and height of the images that the keys of a device show.
pub async fn key_size(device: &str) -> u32 {
	// Plugins that provide devices resize the images themselves.
	crate::elgato::key_size(device).await.unwrap_or(SIZE)
}

/// Sends a frame of the animated picture of a key to a device.
pub async fn send_frame(context: &crate::shared::Context, frame: RgbaImage) -> Result<(), anyhow::Error> {
	let frame = DynamicImage::from(DynamicImage::from(frame).into_rgb8());
	let plugin = DEVICE_NAMESPACES.read().await.get(&context.device[..2]).cloned();
	match plugin {
		// Messages for plugins that are not running are kept until they are, which would be too much for frames.
		Some(plugin) if !crate::events::registered_plugins().await.contains(&plugin) => Ok(()),
		Some(_) => send_image(context, Some(to_jpeg_data_url(&frame)?)).await,
		None => crate::elgato::update_key(context, frame).await,
	}
}

fn to_jpeg_data_url(frame: &DynamicImage) -> Result<String, anyhow::Error> {
	let mut bytes = vec![];
	JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(frame)?;
	Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

async fn to_encoder_jpeg_data_uri(context: &crate::shared::Context, image: &str) -> Result<String, anyhow::Error> {
	let data = image.split_once(',').unwrap().1;
	let bytes = base64::engine::general_purpose::STANDARD.decode(data)?;

	let img = generate_encoder_image(context, &bytes).await?;

	let mut buf = Vec::new();
	img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Jpeg)?;
	let encoded = base64::engine::general_purpose::STANDARD.encode(&buf);

	Ok(format!("data:image/jpeg;base64,{encoded}"))
}

pub async fn clear_screen(device: String) -> Result<(), anyhow::Error> {
	if let Some(plugin) = DEVICE_NAMESPACES.read().await.get(&device[..2]) {
		send_to_plugin(
			plugin,
			&SetImageEvent {
				event: "setImage",
				device,
				controller: None,
				position: None,
				image: None,
			},
		)
		.await?;
	} else if device.starts_with("sd-") {
		crate::elgato::clear_screen(&device).await?;
	}

	Ok(())
}

#[derive(Serialize)]
struct SetBrightnessEvent {
	event: &'static str,
	device: String,
	brightness: u8,
}

/// Set the brightness for all devices.
pub async fn set_brightness(brightness: u8) -> Result<(), anyhow::Error> {
	for device in crate::shared::DEVICES.iter() {
		set_device_brightness(&device.id, brightness).await?;
	}

	Ok(())
}

/// Set the brightness for a specific device.
pub async fn set_device_brightness(device: &str, brightness: u8) -> Result<(), anyhow::Error> {
	if crate::device_sleep::is_device_sleeping(device) {
		return Ok(());
	}

	if let Some(plugin) = DEVICE_NAMESPACES.read().await.get(&device[..2]) {
		send_to_plugin(
			plugin,
			&SetBrightnessEvent {
				event: "setBrightness",
				device: device.to_owned(),
				brightness,
			},
		)
		.await?;
	} else if device.starts_with("sd-") {
		crate::elgato::set_brightness(device, brightness).await;
	}

	Ok(())
}
