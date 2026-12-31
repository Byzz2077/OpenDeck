//! Plays animated pictures on the keys of devices.
//!
//! The window cannot do this itself, as its timers are slowed down while it is hidden. It describes how a key looks instead,
//! and the frames are drawn here for as long as the key shows them.

use crate::shared::{Context, DEVICES};

use std::io::{BufRead, Cursor, Seek};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dashmap::DashMap;
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, Delay, DynamicImage, Frame as GifFrame, Rgba, RgbaImage};
use serde::Deserialize;
use tokio::sync::Mutex;

/// Width and height of the pictures that are drawn. No device has keys with a higher resolution.
const SIZE: u32 = 144;
/// The shortest time that a frame is shown for. Faster animations skip frames, as each of them has to be sent to the device.
const MIN_DELAY: Duration = Duration::from_millis(50);
/// Longer animations skip frames as well, as all of them are kept in memory while they are shown.
const MAX_FRAMES: usize = 150;
/// Animations are cut off after this time.
const MAX_DURATION: Duration = Duration::from_secs(60);
/// The part of a key that is left empty on each side while it is pressed, in the same way as in `rendererHelper.ts`.
const PRESSED_MARGIN: f32 = 0.1;

struct Frame {
	image: RgbaImage,
	delay: Duration,
}

/// How a key with an animated picture looks.
#[derive(Clone, Deserialize)]
pub struct Animation {
	/// The picture, as a data URL or the path of a file.
	source: String,
	/// A data URL of everything that is drawn on top of the picture, such as the title.
	overlay: Option<String>,
	background: String,
	/// Size of the picture in percent.
	scale: f32,
	/// Clockwise rotation of the picture in degrees. The overlay is already rotated.
	rotation: u16,
	pressed: bool,
}

/// The parts of a key that stay the same in each frame.
struct Look {
	overlay: Option<RgbaImage>,
	background: Rgba<u8>,
	scale: f32,
	rotation: u16,
	pressed: bool,
}

impl Look {
	fn new(animation: &Animation) -> Result<Self> {
		let overlay = match &animation.overlay {
			Some(overlay) => {
				let overlay = image::load_from_memory(&read_source(overlay)?)?.into_rgba8();
				Some(if overlay.dimensions() == (SIZE, SIZE) {
					overlay
				} else {
					imageops::resize(&overlay, SIZE, SIZE, FilterType::Triangle)
				})
			}
			None => None,
		};
		Ok(Self {
			overlay,
			background: parse_colour(&animation.background),
			scale: animation.scale / 100.0,
			rotation: animation.rotation,
			pressed: animation.pressed,
		})
	}

	fn draw(&self, frame: &Frame) -> DynamicImage {
		let mut key = RgbaImage::from_pixel(SIZE, SIZE, self.background);
		overlay_centred(&mut key, &frame.image, self.scale);
		let mut key = match self.rotation {
			90 => imageops::rotate90(&key),
			180 => imageops::rotate180(&key),
			270 => imageops::rotate270(&key),
			_ => key,
		};
		if let Some(overlay) = &self.overlay {
			imageops::overlay(&mut key, overlay, 0, 0);
		}
		if self.pressed {
			let mut smaller = RgbaImage::from_pixel(SIZE, SIZE, Rgba([0, 0, 0, 255]));
			overlay_centred(&mut smaller, &key, 1.0 - PRESSED_MARGIN * 2.0);
			key = smaller;
		}
		DynamicImage::ImageRgba8(key).into_rgb8().into()
	}
}

fn overlay_centred(below: &mut RgbaImage, image: &RgbaImage, scale: f32) {
	let size = ((SIZE as f32 * scale).round() as u32).max(1);
	let offset = (SIZE as i64 - size as i64) / 2;
	if size == SIZE {
		imageops::overlay(below, image, 0, 0);
	} else {
		imageops::overlay(below, &resize(image, size, size), offset, offset);
	}
}

/// Resizes an image without mixing the invisible colour of transparent pixels into the ones next to them.
fn resize(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
	if image.pixels().all(|pixel| pixel[3] == 255) {
		return imageops::resize(image, width, height, FilterType::Triangle);
	}
	let mut image = image.clone();
	for Rgba([r, g, b, a]) in image.pixels_mut() {
		for channel in [r, g, b] {
			*channel = (*channel as u16 * *a as u16 / 255) as u8;
		}
	}
	let mut image = imageops::resize(&image, width, height, FilterType::Triangle);
	for Rgba([r, g, b, a]) in image.pixels_mut().filter(|pixel| pixel[3] > 0) {
		for channel in [r, g, b] {
			*channel = (*channel as u16 * 255 / *a as u16).min(255) as u8;
		}
	}
	image
}

fn parse_colour(colour: &str) -> Rgba<u8> {
	let channel = |index: usize| colour.get(1 + index * 2..3 + index * 2).and_then(|digits| u8::from_str_radix(digits, 16).ok()).unwrap_or(0);
	Rgba([channel(0), channel(1), channel(2), 255])
}

fn read_source(source: &str) -> Result<Vec<u8>> {
	if source.starts_with("data:") {
		Ok(STANDARD.decode(source.split_once(";base64,").context("the data URL has no base64")?.1)?)
	} else {
		Ok(std::fs::read(source)?)
	}
}

/// Reads the frames of an animation. Pictures that do not move have at most one.
fn decode(bytes: &[u8], fit: impl Fn(RgbaImage) -> RgbaImage) -> Result<Vec<Frame>> {
	let frames = match image::guess_format(bytes)? {
		image::ImageFormat::Gif => GifDecoder::new(Cursor::new(bytes))?.into_frames(),
		image::ImageFormat::WebP => webp_frames(Cursor::new(bytes))?,
		_ => return Ok(vec![]),
	};

	let mut thinner = Thinner::new(MIN_DELAY);
	let mut duration = Duration::ZERO;
	for frame in frames {
		let frame = match frame {
			Ok(frame) => frame,
			// Browsers play files with a damaged end as well.
			Err(_) if !thinner.frames.is_empty() => break,
			Err(error) => return Err(error.into()),
		};
		let delay = match Duration::from(frame.delay()) {
			// Browsers do the same, and animations are made with that in mind.
			delay if delay <= Duration::from_millis(10) => Duration::from_millis(100),
			delay => delay,
		};
		thinner.push(delay, || fit(frame.into_buffer()));
		duration += delay;
		if duration >= MAX_DURATION {
			break;
		}
	}

	let mut frames = thinner.frames;
	if frames.len() > MAX_FRAMES {
		let mut thinner = Thinner::new(duration / MAX_FRAMES as u32);
		for frame in frames {
			thinner.push(frame.delay, || frame.image);
		}
		frames = thinner.frames;
	}
	Ok(frames)
}

fn webp_frames<'a, R: BufRead + Seek + 'a>(reader: R) -> Result<image::Frames<'a>> {
	let decoder = WebPDecoder::new(reader)?;
	Ok(if decoder.has_animation() {
		decoder.into_frames()
	} else {
		image::Frames::new(Box::new(std::iter::empty()))
	})
}

/// Leaves out frames that would be shown for too short a time, without changing the speed of the animation.
struct Thinner {
	min_delay: Duration,
	frames: Vec<Frame>,
}

impl Thinner {
	fn new(min_delay: Duration) -> Self {
		Self { min_delay, frames: vec![] }
	}

	fn push(&mut self, delay: Duration, image: impl FnOnce() -> RgbaImage) {
		match self.frames.last_mut() {
			Some(last) if last.delay < self.min_delay => last.delay += delay,
			_ => self.frames.push(Frame { image: image(), delay }),
		}
	}
}

/// Prepares a picture to be used as the animated picture of a key. Returns nothing if it does not move.
pub fn import(image: &str) -> Result<Option<String>> {
	let frames = decode(&read_source(image)?, |image| {
		// The whole picture is shown, with empty space next to it if it is not square.
		let (width, height) = image.dimensions();
		let scale = SIZE as f32 / width.max(height) as f32;
		let scaled = |length: u32| ((length as f32 * scale).round() as u32).clamp(1, SIZE);
		let (width, height) = (scaled(width), scaled(height));
		let mut square = RgbaImage::new(SIZE, SIZE);
		imageops::replace(&mut square, &resize(&image, width, height), (SIZE - width) as i64 / 2, (SIZE - height) as i64 / 2);
		// GIFs have no partial transparency.
		for pixel in square.pixels_mut() {
			if pixel[3] < 128 {
				*pixel = Rgba([0; 4]);
			} else {
				pixel[3] = 255;
			}
		}
		square
	})?;
	if frames.len() < 2 {
		return Ok(None);
	}

	let mut bytes = vec![];
	let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
	encoder.set_repeat(Repeat::Infinite)?;
	for frame in frames {
		encoder.encode_frame(GifFrame::from_parts(frame.image, 0, 0, Delay::from_saturating_duration(frame.delay)))?;
	}
	drop(encoder);
	Ok(Some(format!("data:image/gif;base64,{}", STANDARD.encode(bytes))))
}

struct Player {
	source: String,
	look: Look,
	/// Missing until they have been read.
	frames: Option<Vec<Frame>>,
	index: usize,
}

impl Player {
	fn draw(&self) -> Option<DynamicImage> {
		self.frames.as_ref()?.get(self.index).map(|frame| self.look.draw(frame))
	}
}

/// What a slot of a device shows. It is locked while an image is sent, so that a late frame never replaces a newer image.
#[derive(Default)]
struct Slot {
	player: Option<Player>,
	/// Changes whenever another animation or none is shown, which ends the task of the previous one.
	generation: u64,
}

impl Slot {
	fn stop(&mut self) {
		self.player = None;
		self.generation += 1;
	}
}

type SlotKey = (String, String, u8);
static SLOTS: LazyLock<DashMap<SlotKey, Arc<Mutex<Slot>>>> = LazyLock::new(DashMap::new);

fn slot(context: &Context) -> Arc<Mutex<Slot>> {
	SLOTS.entry((context.device.clone(), context.controller.clone(), context.position)).or_default().clone()
}

/// Whether a slot is a key with a display. Other displays are redrawn as a whole, which is too slow for animations.
fn is_supported(context: &Context) -> bool {
	context.controller == "Keypad"
		&& DEVICES
			.get(&context.device)
			.is_some_and(|device| (context.position as u16) < device.rows as u16 * device.columns as u16)
}

/// Shows an image in a slot in place of what it has shown so far. If there is an animation, the image is only shown until its frames are known.
pub async fn show(context: Context, image: Option<String>, animation: Option<Animation>) -> Result<()> {
	let slot_lock = slot(&context);
	let mut slot = slot_lock.lock().await;

	let Some(animation) = animation.filter(|_| image.is_some() && is_supported(&context)) else {
		slot.stop();
		return crate::events::outbound::devices::send_image(&context, image).await;
	};
	let look = match Look::new(&animation) {
		Ok(look) => look,
		Err(error) => {
			slot.stop();
			log::warn!("Failed to read the look of an animated key: {error}");
			return crate::events::outbound::devices::send_image(&context, image).await;
		}
	};

	// The animation goes on if only something else has changed, such as the title or whether the key is pressed.
	if let Some(player) = slot.player.as_mut().filter(|player| player.source == animation.source) {
		player.look = look;
		return match player.draw() {
			Some(frame) => crate::events::outbound::devices::send_frame(&context, frame).await,
			None => crate::events::outbound::devices::send_image(&context, image).await,
		};
	}

	slot.stop();
	slot.player = Some(Player {
		source: animation.source.clone(),
		look,
		frames: None,
		index: 0,
	});
	tokio::spawn(play(context.clone(), slot_lock.clone(), slot.generation, animation.source));
	crate::events::outbound::devices::send_image(&context, image).await
}

async fn play(context: Context, slot: Arc<Mutex<Slot>>, generation: u64, source: String) {
	let frames = tokio::task::spawn_blocking(move || decode(&read_source(&source)?, |image| if image.dimensions() == (SIZE, SIZE) { image } else { resize(&image, SIZE, SIZE) })).await;
	let frames = match frames {
		Ok(Ok(frames)) if frames.len() > 1 => frames,
		Ok(Ok(_)) => return,
		Ok(Err(error)) => return log::warn!("Failed to read an animated picture: {error}"),
		Err(error) => return log::warn!("Failed to read an animated picture: {error}"),
	};

	let mut next = Instant::now();
	let mut frames = Some(frames);
	loop {
		{
			let mut slot = slot.lock().await;
			if slot.generation != generation {
				return;
			}
			let Some(player) = &mut slot.player else { return };
			if let Some(frames) = frames.take() {
				player.frames = Some(frames);
			} else {
				player.index = (player.index + 1) % player.frames.as_ref().map_or(1, Vec::len);
			}
			next += player.frames.as_ref().map_or(MIN_DELAY, |frames| frames[player.index].delay);

			// Nobody can see the keys of a sleeping device.
			if !crate::device_sleep::is_device_sleeping(&context.device)
				&& let Some(frame) = player.draw()
				&& let Err(error) = crate::events::outbound::devices::send_frame(&context, frame).await
			{
				log::warn!("Failed to show a frame of an animated picture: {error}");
				return slot.stop();
			}
		}

		// A device that is too slow drops behind, rather than being sent several frames at once.
		let now = Instant::now();
		next = next.max(now);
		tokio::time::sleep(next - now).await;
	}
}

/// Stops the animation of a slot, and leaves its last frame there.
pub async fn stop(context: &Context) {
	slot(context).lock().await.stop();
}

/// Stops the animations of a device, or of all devices. No more frames are sent once this returns.
pub async fn stop_all(device: Option<&str>) {
	let slots = SLOTS
		.iter()
		.filter(|entry| device.is_none_or(|device| entry.key().0 == device))
		.map(|entry| entry.value().clone())
		.collect::<Vec<_>>();
	for slot in slots {
		slot.lock().await.stop();
	}
}

pub fn to_jpeg_data_url(frame: &DynamicImage) -> Result<String> {
	let mut bytes = vec![];
	JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(frame)?;
	Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
	use super::*;

	const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
	const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
	const CLEAR: Rgba<u8> = Rgba([0; 4]);

	fn gif(width: u32, height: u32, frames: &[(Rgba<u8>, u64)]) -> String {
		let mut bytes = vec![];
		let mut encoder = GifEncoder::new(&mut bytes);
		for (colour, delay) in frames {
			let delay = Delay::from_saturating_duration(Duration::from_millis(*delay));
			encoder.encode_frame(GifFrame::from_parts(RgbaImage::from_pixel(width, height, *colour), 0, 0, delay)).unwrap();
		}
		drop(encoder);
		format!("data:image/gif;base64,{}", STANDARD.encode(bytes))
	}

	fn frames(source: &str) -> Vec<Frame> {
		decode(&read_source(source).unwrap(), |image| image).unwrap()
	}

	fn total(frames: &[Frame]) -> u128 {
		frames.iter().map(|frame| frame.delay.as_millis()).sum()
	}

	fn look() -> Look {
		Look {
			overlay: None,
			background: Rgba([0, 0, 0, 255]),
			scale: 1.0,
			rotation: 0,
			pressed: false,
		}
	}

	fn is_close(image: &DynamicImage, x: u32, y: u32, colour: Rgba<u8>) -> bool {
		let pixel = image.to_rgba8().get_pixel(x, y).0;
		pixel.iter().zip(colour.0).all(|(a, b)| a.abs_diff(b) < 12)
	}

	#[test]
	fn still_pictures_are_not_animations() {
		assert!(import(&gif(10, 10, &[(RED, 100)])).unwrap().is_none());
		let mut png = Cursor::new(vec![]);
		RgbaImage::new(1, 1).write_to(&mut png, image::ImageFormat::Png).unwrap();
		assert!(import(&format!("data:image/png;base64,{}", STANDARD.encode(png.into_inner()))).unwrap().is_none());
		assert!(import("data:image/gif;base64,AAAA").is_err());
	}

	#[test]
	fn imported_animations_are_square_and_show_the_whole_picture() {
		let animation = import(&gif(300, 100, &[(RED, 100), (BLUE, 250)])).unwrap().unwrap();
		let frames = frames(&animation);
		assert_eq!(frames.iter().map(|frame| frame.delay.as_millis()).collect::<Vec<_>>(), [100, 250]);
		for (frame, colour) in frames.iter().zip([RED, BLUE]) {
			assert_eq!(frame.image.dimensions(), (SIZE, SIZE));
			assert_eq!(frame.image.get_pixel(SIZE / 2, 5)[3], 0);
			let image = DynamicImage::ImageRgba8(frame.image.clone());
			assert!(is_close(&image, 2, SIZE / 2, colour));
			assert!(is_close(&image, SIZE / 2, SIZE / 2, colour));
		}
	}

	#[test]
	fn transparent_frames_do_not_keep_the_previous_one() {
		let animation = import(&gif(20, 20, &[(RED, 100), (CLEAR, 100)])).unwrap().unwrap();
		assert_eq!(frames(&animation)[1].image.get_pixel(50, 50)[3], 0);
	}

	#[test]
	fn fast_animations_skip_frames_but_keep_their_speed() {
		let fast = (0..100).map(|i| (if i % 2 == 0 { RED } else { BLUE }, 20)).collect::<Vec<_>>();
		let frames = frames(&gif(4, 4, &fast));
		assert_eq!(total(&frames), 2000);
		assert!(frames.iter().rev().skip(1).all(|frame| frame.delay.as_millis() == 60));
	}

	#[test]
	fn animations_at_the_highest_speed_keep_all_frames() {
		let frames = frames(&gif(4, 4, &[(RED, 50); 20]));
		assert_eq!(frames.len(), 20);
	}

	#[test]
	fn long_animations_are_limited() {
		let long = frames(&gif(2, 2, &[(RED, 100); 400]));
		assert_eq!(total(&long), 40_000);
		assert!(long.len() <= MAX_FRAMES + 1 && long.len() > MAX_FRAMES / 2, "{} frames", long.len());
		assert!(total(&frames(&gif(2, 2, &[(RED, 1000); 100]))) <= MAX_DURATION.as_millis());
	}

	#[test]
	fn missing_delays_are_the_same_as_in_browsers() {
		assert_eq!(total(&frames(&gif(2, 2, &[(RED, 0), (BLUE, 10)]))), 200);
	}

	#[test]
	fn keys_are_drawn_with_everything_that_belongs_to_them() {
		let mut image = RgbaImage::from_pixel(SIZE, SIZE, RED);
		imageops::replace(&mut image, &RgbaImage::from_pixel(SIZE / 2, SIZE, BLUE), 0, 0);
		let frame = Frame { image, delay: MIN_DELAY };

		let key = look().draw(&frame);
		assert!(is_close(&key, 10, 72, BLUE) && is_close(&key, 130, 72, RED));

		let green = Rgba([0, 255, 0, 255]);
		let half = Look {
			scale: 0.5,
			background: parse_colour("#00FF00"),
			..look()
		}
		.draw(&frame);
		assert!(is_close(&half, 10, 72, green) && is_close(&half, 50, 72, BLUE) && is_close(&half, 90, 72, RED));

		let double = Look { scale: 2.0, ..look() }.draw(&frame);
		assert!(is_close(&double, 2, 2, BLUE) && is_close(&double, 141, 141, RED));

		let rotated = Look { rotation: 90, ..look() }.draw(&frame);
		assert!(is_close(&rotated, 72, 10, BLUE) && is_close(&rotated, 72, 130, RED));

		let mut overlay = RgbaImage::new(SIZE, SIZE);
		overlay.put_pixel(20, 20, green);
		let titled = Look { overlay: Some(overlay), ..look() }.draw(&frame);
		assert!(is_close(&titled, 20, 20, green) && is_close(&titled, 22, 20, BLUE));

		let pressed = Look { pressed: true, ..look() }.draw(&frame);
		assert!(is_close(&pressed, 5, 72, Rgba([0, 0, 0, 255])) && is_close(&pressed, 20, 72, BLUE));
	}

	#[test]
	fn colours_can_have_transparency() {
		assert_eq!(parse_colour("#0a141e"), Rgba([10, 20, 30, 255]));
		assert_eq!(parse_colour("#0a141e80"), Rgba([10, 20, 30, 255]));
		assert_eq!(parse_colour(""), Rgba([0, 0, 0, 255]));
	}
}
