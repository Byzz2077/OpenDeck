//! Draws the frames of animated pictures in the same way as `rendererHelper.ts` draws keys with still ones.

use crate::animated_pictures::resize;

use anyhow::Result;
use image::{Rgba, RgbaImage, imageops};
use serde::Deserialize;

/// The part of a key that is left empty on each side while it is pressed.
const PRESSED_MARGIN: f32 = 0.1;

/// How a key with an animated picture looks, as described by the window.
#[derive(Clone, Deserialize)]
pub struct Animation {
	/// The picture, as a data URL or the path of a file.
	pub source: String,
	/// A data URL of everything that is drawn on top of the picture, such as the title.
	overlay: Option<String>,
	background: String,
	/// Size of the picture in percent.
	scale: f32,
	/// How far it is moved from the centre, in percent of the size of the key.
	x: f32,
	y: f32,
	/// Clockwise rotation of the picture in degrees. The overlay is already rotated.
	rotation: u16,
	pressed: bool,
}

/// The same with everything prepared that does not depend on the frame.
pub struct Look {
	/// Width and height of the key.
	size: u32,
	/// The part of it that is used, which is smaller while it is pressed.
	used: u32,
	overlay: Option<RgbaImage>,
	background: Rgba<u8>,
	scale: f32,
	x: f32,
	y: f32,
	rotation: u16,
}

/// The part of a frame that is drawn, and where it is drawn on the key.
struct Span {
	from: u32,
	taken: u32,
	start: u32,
	length: u32,
}

impl Look {
	pub fn new(animation: &Animation, size: u32) -> Result<Self> {
		let used = if animation.pressed { (size as f32 * (1.0 - PRESSED_MARGIN * 2.0)).round() as u32 } else { size };
		let overlay = match &animation.overlay {
			Some(overlay) => {
				let overlay = image::load_from_memory(&crate::pictures::decode_data_url(overlay)?)?.into_rgba8();
				Some(resize(&overlay, used, used))
			}
			None => None,
		};
		Ok(Self {
			size,
			used,
			overlay,
			background: parse_colour(&animation.background),
			scale: animation.scale / 100.0,
			x: animation.x / 100.0,
			y: animation.y / 100.0,
			rotation: animation.rotation,
		})
	}

	/// Which part of a frame can be seen in one direction, or nothing if the picture is moved out of the key.
	fn visible(&self, offset: f32, frame: u32) -> Option<Span> {
		let used = self.used as f32;
		let size = used * self.scale;
		let first = (used - size) / 2.0 + used * offset;
		let (start, end) = (first.max(0.0), (first + size).min(used));
		if end - start < 0.5 {
			return None;
		}
		let from = (((start - first) / size * frame as f32).round() as u32).min(frame - 1);
		let taken = (((end - start) / size * frame as f32).round() as u32).clamp(1, frame - from);
		let position = (start.round() as u32).min(self.used - 1);
		Some(Span {
			from,
			taken,
			start: position,
			length: (end.round() as u32).saturating_sub(position).max(1),
		})
	}

	pub fn draw(&self, frame: &RgbaImage) -> RgbaImage {
		let mut key = RgbaImage::from_pixel(self.used, self.used, self.background);
		if let (Some(across), Some(down)) = (self.visible(self.x, frame.width()), self.visible(self.y, frame.height())) {
			// Only the part that can be seen is resized.
			let part = imageops::crop_imm(frame, across.from, down.from, across.taken, down.taken).to_image();
			imageops::overlay(&mut key, &resize(&part, across.length, down.length), across.start.into(), down.start.into());
		}
		let mut key = match self.rotation {
			90 => imageops::rotate90(&key),
			180 => imageops::rotate180(&key),
			270 => imageops::rotate270(&key),
			_ => key,
		};
		if let Some(overlay) = &self.overlay {
			imageops::overlay(&mut key, overlay, 0, 0);
		}
		if self.used == self.size {
			return key;
		}

		let mut pressed = RgbaImage::from_pixel(self.size, self.size, Rgba([0, 0, 0, 255]));
		let margin = (self.size - self.used) as i64 / 2;
		imageops::replace(&mut pressed, &key, margin, margin);
		pressed
	}
}

fn parse_colour(colour: &str) -> Rgba<u8> {
	let channel = |index: usize| colour.get(1 + index * 2..3 + index * 2).and_then(|digits| u8::from_str_radix(digits, 16).ok()).unwrap_or(0);
	Rgba([channel(0), channel(1), channel(2), 255])
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::animated_pictures::SIZE;
	use crate::animated_pictures::tests::{BLUE, RED};

	const GREEN: Rgba<u8> = Rgba([0, 255, 0, 255]);
	const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

	/// The sizes of the keys of all devices.
	const SIZES: [u32; 5] = [72, 80, 96, 120, SIZE];

	fn look(size: u32) -> Animation {
		assert!(size <= SIZE);
		Animation {
			source: String::new(),
			overlay: None,
			background: "#000000".to_owned(),
			scale: 100.0,
			x: 0.0,
			y: 0.0,
			rotation: 0,
			pressed: false,
		}
	}

	/// The left half is blue, and the right half is red.
	fn frame() -> RgbaImage {
		RgbaImage::from_fn(SIZE, SIZE, |x, _| if x < SIZE / 2 { BLUE } else { RED })
	}

	/// Draws a key, and checks its colour at positions that are given as parts of its size.
	fn check(size: u32, animation: Animation, expected: &[(f32, f32, Rgba<u8>)]) {
		let key = Look::new(&animation, size).unwrap().draw(&frame());
		assert_eq!(key.dimensions(), (size, size));
		for (x, y, colour) in expected {
			let pixel = key.get_pixel((x * size as f32) as u32, (y * size as f32) as u32);
			assert!(pixel.0.iter().zip(colour.0).all(|(a, b)| a.abs_diff(b) < 12), "{pixel:?} is not {colour:?} at {x}, {y} of {size}");
		}
	}

	#[test]
	fn keys_are_drawn_with_everything_that_belongs_to_them() {
		for size in SIZES {
			check(size, look(size), &[(0.1, 0.5, BLUE), (0.9, 0.5, RED)]);

			let small = Animation {
				scale: 50.0,
				background: "#00FF00".to_owned(),
				..look(size)
			};
			check(size, small, &[(0.1, 0.5, GREEN), (0.35, 0.5, BLUE), (0.65, 0.5, RED), (0.5, 0.1, GREEN)]);

			let large = Animation { scale: 200.0, ..look(size) };
			check(size, large, &[(0.02, 0.02, BLUE), (0.45, 0.5, BLUE), (0.55, 0.5, RED), (0.98, 0.98, RED)]);

			check(size, Animation { rotation: 90, ..look(size) }, &[(0.5, 0.1, BLUE), (0.5, 0.9, RED)]);
			check(size, Animation { rotation: 180, ..look(size) }, &[(0.1, 0.5, RED), (0.9, 0.5, BLUE)]);
			check(size, Animation { rotation: 270, ..look(size) }, &[(0.5, 0.1, RED), (0.5, 0.9, BLUE)]);

			let pressed = Animation { pressed: true, ..look(size) };
			check(size, pressed, &[(0.05, 0.5, BLACK), (0.95, 0.5, BLACK), (0.15, 0.5, BLUE), (0.85, 0.5, RED), (0.5, 0.05, BLACK)]);
		}
	}

	#[test]
	fn pictures_can_be_moved() {
		for size in SIZES {
			let green = "#00FF00".to_owned();
			let right = Animation {
				x: 25.0,
				background: green.clone(),
				..look(size)
			};
			check(size, right.clone(), &[(0.1, 0.5, GREEN), (0.5, 0.5, BLUE), (0.9, 0.5, RED)]);
			// It is moved before it is rotated, in the same way as in the window.
			check(size, Animation { rotation: 90, ..right }, &[(0.5, 0.1, GREEN), (0.5, 0.5, BLUE), (0.5, 0.9, RED)]);

			// Only the right half can be seen.
			let enlarged = Animation {
				scale: 200.0,
				x: -50.0,
				y: 50.0,
				..look(size)
			};
			check(size, enlarged, &[(0.05, 0.05, RED), (0.5, 0.5, RED), (0.95, 0.95, RED)]);

			let small = Animation {
				scale: 50.0,
				x: 25.0,
				y: -25.0,
				background: green.clone(),
				..look(size)
			};
			check(size, small, &[(0.25, 0.25, GREEN), (0.6, 0.25, BLUE), (0.9, 0.25, RED), (0.75, 0.75, GREEN)]);

			let gone = Animation {
				x: 200.0,
				background: green,
				..look(size)
			};
			check(size, gone, &[(0.1, 0.5, GREEN), (0.9, 0.5, GREEN)]);
		}
	}

	#[test]
	fn the_title_is_drawn_on_top() {
		use base64::Engine;
		// The window may draw it with another resolution.
		let overlay = RgbaImage::from_fn(240, 240, |_, y| if y > 160 { GREEN } else { Rgba([0; 4]) });
		let mut png = std::io::Cursor::new(vec![]);
		overlay.write_to(&mut png, image::ImageFormat::Png).unwrap();
		let overlay = Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner())));
		for size in SIZES {
			let titled = Animation {
				overlay: overlay.clone(),
				..look(size)
			};
			check(size, titled.clone(), &[(0.1, 0.9, GREEN), (0.1, 0.5, BLUE), (0.9, 0.9, GREEN)]);
			check(size, Animation { pressed: true, ..titled }, &[(0.15, 0.85, GREEN), (0.15, 0.5, BLUE), (0.05, 0.9, BLACK)]);
		}
	}

	#[test]
	fn colours_can_have_transparency() {
		assert_eq!(parse_colour("#0a141e"), Rgba([10, 20, 30, 255]));
		assert_eq!(parse_colour("#0a141e80"), Rgba([10, 20, 30, 255]));
		assert_eq!(parse_colour(""), Rgba([0, 0, 0, 255]));
	}
}
