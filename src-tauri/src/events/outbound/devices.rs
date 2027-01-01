use super::{send_to_all_plugins, send_to_plugin};

use crate::animated_pictures::SIZE;
use crate::plugins::{DEVICE_NAMESPACES, info_param::DeviceInfo};

use std::sync::Arc;

use base64::Engine;
use image::DynamicImage;
use image::codecs::jpeg::JpegEncoder;
use serde::Serialize;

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

/// What is shown in a slot. It is only converted if that is necessary for the device.
pub enum Picture {
	/// A data URL.
	Encoded(String),
	Drawn(DynamicImage),
}

impl Picture {
	fn into_image(self) -> Result<DynamicImage, anyhow::Error> {
		match self {
			Self::Encoded(url) => Ok(image::load_from_memory(&crate::pictures::decode_data_url(&url)?)?),
			Self::Drawn(image) => Ok(image),
		}
	}

	fn into_data_url(self) -> Result<String, anyhow::Error> {
		match self {
			Self::Encoded(url) => Ok(url),
			Self::Drawn(image) => {
				let mut bytes = vec![];
				JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&image.into_rgb8())?;
				Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
			}
		}
	}
}

/// The plugin that provides a device, or nothing if it is used directly.
async fn provider(device: &str) -> Option<String> {
	DEVICE_NAMESPACES.read().await.get(device.get(..2)?).cloned()
}

/// Sends an image to a device. Use `animations::show` to replace what a slot shows.
pub async fn send_image(context: &crate::shared::Context, picture: Option<Picture>) -> Result<(), anyhow::Error> {
	if let Some(plugin) = provider(&context.device).await {
		send_to_plugin(
			&plugin,
			&SetImageEvent {
				event: "setImage",
				device: context.device.clone(),
				controller: Some(context.controller.clone()),
				position: Some(context.position),
				image: picture.map(Picture::into_data_url).transpose()?,
			},
		)
		.await
	} else {
		crate::elgato::show(context, picture.map(Picture::into_image).transpose()?).await
	}
}

/// Width and height of the images that the keys of a device show.
pub fn key_size(device: &str) -> u32 {
	// Plugins that provide devices resize the images themselves.
	crate::elgato::key_size(device).unwrap_or(SIZE)
}

/// A frame of an animated picture in the format that a device expects, so that it can be sent again without converting it once more.
#[derive(Clone)]
pub enum Frame {
	/// A data URL, for plugins that provide devices.
	Url(Arc<str>),
	Encoded(Arc<[u8]>),
}

/// Converts a frame for a device. Returns nothing if the device is not connected.
pub async fn encode_frame(device: &str, frame: image::RgbaImage) -> Result<Option<Frame>, anyhow::Error> {
	let frame = DynamicImage::from(DynamicImage::from(frame).into_rgb8());
	if provider(device).await.is_some() {
		return Ok(Some(Frame::Url(Picture::Drawn(frame).into_data_url()?.into())));
	}
	Ok(crate::elgato::encode_key(device, frame)?.map(|bytes| Frame::Encoded(bytes.into())))
}

/// Sends a frame of the animated picture of a key to a device.
pub async fn send_frame(context: &crate::shared::Context, frame: Frame) -> Result<(), anyhow::Error> {
	let url = match frame {
		Frame::Encoded(bytes) => return crate::elgato::show_encoded(context, &bytes).await,
		Frame::Url(url) => url,
	};
	if let Some(plugin) = provider(&context.device).await
		&& !crate::events::is_registered(&plugin)
	{
		// Messages for plugins that are not running are kept until they are, which would be too much for frames.
		return Ok(());
	}
	send_image(context, Some(Picture::Encoded(url.to_string()))).await
}

pub async fn clear_screen(device: String) -> Result<(), anyhow::Error> {
	if let Some(plugin) = provider(&device).await {
		send_to_plugin(
			&plugin,
			&SetImageEvent {
				event: "setImage",
				device,
				controller: None,
				position: None,
				image: None,
			},
		)
		.await
	} else {
		crate::elgato::clear_screen(&device).await
	}
}

#[derive(Serialize)]
struct SetBrightnessEvent {
	event: &'static str,
	device: String,
	brightness: u8,
}

/// Sends a brightness to a device. Use `device_sleep::apply_brightness` to set the one that it should have.
pub async fn send_brightness(device: &str, brightness: u8) -> Result<(), anyhow::Error> {
	if let Some(plugin) = provider(device).await {
		send_to_plugin(
			&plugin,
			&SetBrightnessEvent {
				event: "setBrightness",
				device: device.to_owned(),
				brightness,
			},
		)
		.await
	} else {
		crate::elgato::set_brightness(device, brightness).await
	}
}
