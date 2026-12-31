//! Converts animated pictures to the format they are stored in.
//!
//! That is a lossless WebP file with the size of a key, whatever the picture was before. Only the part of a frame that differs
//! from the previous one is stored. It can be read one frame at a time, so its length does not matter for playing it.

use std::hash::{DefaultHasher, Hasher};
use std::io::{BufRead, Cursor, Read, Seek, SeekFrom, Write};
use std::time::Duration;

use anyhow::{Result, bail};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder, webp::WebPEncoder};
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, ExtendedColorType, Frames, ImageDecoder, ImageEncoder, ImageFormat, Limits, Rgba, RgbaImage};

/// Width and height of stored pictures. No device has keys with a higher resolution.
pub const SIZE: u32 = 144;
/// Animations are cut off after this time.
pub const MAX_DURATION: Duration = Duration::from_secs(60);

/// The shortest time that a frame is stored for. GIFs that are meant to have 30 frames per second have delays of 30 ms.
const MIN_DELAY: Duration = Duration::from_millis(30);
/// If the frames of an animation are too short, whole numbers of them are left out in turns as long as it does not get slower than this.
const MAX_EVEN_DELAY: Duration = Duration::from_millis(40);
/// Otherwise, it is reduced to 30 frames per second.
const REDUCED_DELAY: Duration = Duration::from_micros(33_333);
/// Browsers show frames with a shorter delay for longer, as many animations have no useful one.
const MIN_BROWSER_DELAY: Duration = Duration::from_millis(11);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

/// What is known about an animation once it has been converted.
#[derive(Debug)]
pub struct Converted {
	pub first_frame: RgbaImage,
	/// Different for animations with different frames.
	pub hash: u64,
}

/// The frames of an animation, or none if the picture does not move.
pub fn read_frames<'a, R: BufRead + Seek + 'a>(mut source: R) -> Result<Frames<'a>> {
	let mut start = vec![];
	source.by_ref().take(32).read_to_end(&mut start)?;
	source.seek(SeekFrom::Start(0))?;

	let still = || Frames::new(Box::new(std::iter::empty()));
	Ok(match image::guess_format(&start)? {
		ImageFormat::Gif => {
			let mut decoder = GifDecoder::new(source)?;
			decoder.set_limits(Limits::default())?;
			decoder.into_frames()
		}
		ImageFormat::WebP => {
			let decoder = WebPDecoder::new(source)?;
			if decoder.has_animation() { decoder.into_frames() } else { still() }
		}
		ImageFormat::Png => {
			let decoder = PngDecoder::with_limits(source, Limits::default())?;
			if decoder.is_apng()? { decoder.apng()?.into_frames() } else { still() }
		}
		_ => still(),
	})
}

/// Convert an animated picture. Returns nothing if it does not move, in which case the output is of no use.
pub fn convert(source: &[u8], output: impl Write + Seek) -> Result<Option<Converted>> {
	let mut writer = Writer::new(output)?;
	let mut pace = Pace::default();
	let mut time = Duration::ZERO;

	for frame in read_frames(Cursor::new(source))? {
		let frame = match frame {
			Ok(frame) => frame,
			// Browsers play files with a damaged end as well.
			Err(_) if writer.first_frame.is_some() => break,
			Err(error) => return Err(error.into()),
		};
		let delay = match Duration::from(frame.delay()) {
			delay if delay < MIN_BROWSER_DELAY => DEFAULT_DELAY,
			delay => delay,
		};
		if let Some(start) = pace.next(time, delay) {
			writer.push(fit(&frame.into_buffer()), start)?;
		}
		time += delay;
		if time >= MAX_DURATION {
			break;
		}
	}
	writer.finish(time.min(MAX_DURATION))
}

/// Decides which frames of an animation are kept, without changing its speed.
#[derive(Default)]
struct Pace {
	/// The earliest time at which another frame can be shown.
	free: Duration,
}

impl Pace {
	/// Returns the time at which a frame is shown, or nothing if it is left out.
	fn next(&mut self, start: Duration, delay: Duration) -> Option<Duration> {
		if start + delay <= self.free {
			return None;
		}
		let start = start.max(self.free);
		self.free = start + Self::shortest_delay(delay);
		Some(start)
	}

	fn shortest_delay(delay: Duration) -> Duration {
		if delay >= MIN_DELAY {
			return MIN_DELAY;
		}
		let even = delay * MIN_DELAY.as_nanos().div_ceil(delay.as_nanos()) as u32;
		if even <= MAX_EVEN_DELAY { even } else { REDUCED_DELAY }
	}
}

/// Shows the whole picture in a square, with empty space next to it if it is not square itself.
fn fit(image: &RgbaImage) -> RgbaImage {
	let (width, height) = image.dimensions();
	let scale = SIZE as f32 / width.max(height) as f32;
	let scaled = |length: u32| ((length as f32 * scale).round() as u32).clamp(1, SIZE);
	let mut square = if (width, height) == (SIZE, SIZE) {
		image.clone()
	} else {
		let (width, height) = (scaled(width), scaled(height));
		let mut square = RgbaImage::new(SIZE, SIZE);
		imageops::replace(&mut square, &resize(image, width, height), (SIZE - width) as i64 / 2, (SIZE - height) as i64 / 2);
		square
	};
	// Invisible pixels with different colours would only take up space.
	for pixel in square.pixels_mut().filter(|pixel| pixel[3] == 0) {
		*pixel = Rgba([0; 4]);
	}
	square
}

/// Resizes an image without mixing the invisible colour of transparent pixels into the ones next to them.
pub fn resize(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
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

/// Writes an animated WebP file. See <https://developers.google.com/speed/webp/docs/riff_container>.
struct Writer<W> {
	output: W,
	hasher: DefaultHasher,
	first_frame: Option<RgbaImage>,
	last_frame: RgbaImage,
	/// The chunk of the last frame and when it starts. It can only be written once it is known when it ends.
	pending: Option<(Vec<u8>, Duration)>,
	frames: usize,
}

/// Where the duration is in the chunk of a frame, after its header, position and size.
const DURATION_OFFSET: usize = 8 + 12;

fn u24(value: u32) -> [u8; 3] {
	let [a, b, c, _] = value.to_le_bytes();
	[a, b, c]
}

impl<W: Write + Seek> Writer<W> {
	fn new(mut output: W) -> Result<Self> {
		// The size of the file is filled in at the end.
		output.write_all(b"RIFF\0\0\0\0WEBPVP8X\x0A\0\0\0")?;
		// It has transparency and is animated.
		output.write_all(&[0b0001_0010, 0, 0, 0])?;
		output.write_all(&u24(SIZE - 1))?;
		output.write_all(&u24(SIZE - 1))?;
		// There is no background colour, and it is repeated forever.
		output.write_all(b"ANIM\x06\0\0\0\0\0\0\0\0\0")?;
		Ok(Self {
			output,
			hasher: DefaultHasher::new(),
			first_frame: None,
			last_frame: RgbaImage::new(SIZE, SIZE),
			pending: None,
			frames: 0,
		})
	}

	fn push(&mut self, frame: RgbaImage, start: Duration) -> Result<()> {
		let area = if self.first_frame.is_none() {
			self.first_frame = Some(frame.clone());
			(0, 0, SIZE, SIZE)
		} else {
			// The last frame is shown for longer if nothing has changed.
			let Some(area) = changed_area(&self.last_frame, &frame) else { return Ok(()) };
			area
		};
		self.write_pending(start)?;

		let (x, y, width, height) = area;
		let part = imageops::crop_imm(&frame, x, y, width, height).to_image();
		let mut picture = vec![];
		WebPEncoder::new_lossless(&mut picture).write_image(&part, width, height, ExtendedColorType::Rgba8)?;
		// The part of the file after its header is the same as in an animation.
		let Some(picture) = picture.get(12..).filter(|picture| picture.starts_with(b"VP8L")) else {
			bail!("a frame was not encoded as expected");
		};

		let mut chunk = Vec::with_capacity(24 + picture.len());
		chunk.extend(b"ANMF");
		chunk.extend((16 + picture.len() as u32).to_le_bytes());
		for value in [x / 2, y / 2, width - 1, height - 1, 0] {
			chunk.extend(u24(value));
		}
		// The area is replaced, and stays as it is when the next frame is shown.
		chunk.push(0b0000_0010);
		chunk.extend(picture);
		self.pending = Some((chunk, start));
		self.last_frame = frame;
		Ok(())
	}

	fn write_pending(&mut self, end: Duration) -> Result<()> {
		if let Some((mut chunk, start)) = self.pending.take() {
			// Both ends are rounded, so that the differences do not add up.
			let duration = (end.as_secs_f64() * 1000.0).round() - (start.as_secs_f64() * 1000.0).round();
			chunk[DURATION_OFFSET..DURATION_OFFSET + 3].copy_from_slice(&u24((duration as u32).max(MIN_BROWSER_DELAY.as_millis() as u32)));
			self.hasher.write(&chunk);
			self.output.write_all(&chunk)?;
			self.frames += 1;
		}
		Ok(())
	}

	fn finish(mut self, end: Duration) -> Result<Option<Converted>> {
		self.write_pending(end)?;
		let size = self.output.stream_position()?;
		self.output.seek(SeekFrom::Start(4))?;
		self.output.write_all(&u32::try_from(size - 8)?.to_le_bytes())?;
		self.output.flush()?;
		Ok(self.first_frame.filter(|_| self.frames > 1).map(|first_frame| Converted {
			first_frame,
			hash: self.hasher.finish(),
		}))
	}
}

/// The smallest area that contains all changes, as its position and size. The position is even, as others can not be stored.
fn changed_area(old: &RgbaImage, new: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
	let row = SIZE as usize * 4;
	let (mut left, mut top, mut right, mut bottom) = (SIZE, SIZE, 0, 0);
	for (y, (old, new)) in old.as_raw().chunks_exact(row).zip(new.as_raw().chunks_exact(row)).enumerate() {
		if old == new {
			continue;
		}
		let differs = |x: &usize| old[x * 4..x * 4 + 4] != new[x * 4..x * 4 + 4];
		let first = (0..SIZE as usize).find(differs)? as u32;
		let last = (0..SIZE as usize).rfind(differs)? as u32;
		left = left.min(first);
		right = right.max(last + 1);
		top = top.min(y as u32);
		bottom = y as u32 + 1;
	}
	let (left, top) = (left & !1, top & !1);
	(right > left).then(|| (left, top, right - left, bottom - top))
}

#[cfg(test)]
pub mod tests {
	use super::*;

	use image::codecs::gif::GifEncoder;
	use image::{Delay, Frame};

	pub const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
	pub const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
	const CLEAR: Rgba<u8> = Rgba([0; 4]);

	pub fn gif(width: u32, height: u32, frames: &[(Rgba<u8>, u64)]) -> Vec<u8> {
		let mut bytes = vec![];
		let mut encoder = GifEncoder::new(&mut bytes);
		for (colour, delay) in frames {
			let delay = Delay::from_saturating_duration(Duration::from_millis(*delay));
			encoder.encode_frame(Frame::from_parts(RgbaImage::from_pixel(width, height, *colour), 0, 0, delay)).unwrap();
		}
		drop(encoder);
		bytes
	}

	/// Frames that are all different, with the same delay.
	fn moving(count: u32, delay: u64) -> Vec<(Rgba<u8>, u64)> {
		(0..count).map(|i| (Rgba([(i % 8 * 32) as u8, (i / 8 % 8 * 32) as u8, 255, 255]), delay)).collect()
	}

	fn write(source: &[u8]) -> Option<(Vec<u8>, Converted)> {
		let mut file = Cursor::new(vec![]);
		let converted = convert(source, &mut file).unwrap()?;
		Some((file.into_inner(), converted))
	}

	/// The frames of a converted animation and how long they are shown for.
	fn converted(source: &[u8]) -> Vec<(RgbaImage, u128)> {
		let (file, _) = write(source).unwrap();
		let frames = read_frames(Cursor::new(file)).unwrap().map(Result::unwrap);
		frames.map(|frame| (frame.buffer().clone(), Duration::from(frame.delay()).as_millis())).collect()
	}

	fn delays(count: u32, delay: u64) -> Vec<u128> {
		converted(&gif(2, 2, &moving(count, delay))).iter().map(|(_, delay)| *delay).collect()
	}

	/// An animation with details, noise and all kinds of transparency, in which only a part changes.
	fn detailed(frames: u32) -> Vec<RgbaImage> {
		(0..frames)
			.map(|i| {
				RgbaImage::from_fn(SIZE, SIZE, |x, y| {
					let inside = (20 + i * 3..61 + i * 3).contains(&x) && (31..78 + i).contains(&y);
					let value = if inside { x * 7 + y * 13 + i * 31 } else { x * y / 9 };
					let alpha = if inside { (x * 5 + i) as u8 } else { 255 - (y % 3) as u8 * 100 };
					if alpha == 0 { CLEAR } else { Rgba([value as u8, (value / 3) as u8, (value * 5) as u8, alpha]) }
				})
			})
			.collect()
	}

	#[test]
	fn frames_are_stored_without_any_loss() {
		let frames = detailed(8);
		let mut file = Cursor::new(vec![]);
		let mut writer = Writer::new(&mut file).unwrap();
		for (i, frame) in frames.iter().enumerate() {
			writer.push(frame.clone(), Duration::from_millis(40 * i as u64)).unwrap();
		}
		assert!(writer.finish(Duration::from_millis(320)).unwrap().is_some());
		let read = read_frames(Cursor::new(file.into_inner())).unwrap().map(|frame| frame.unwrap().into_buffer()).collect::<Vec<_>>();
		assert_eq!(read.len(), frames.len());
		for (read, frame) in read.iter().zip(&frames) {
			assert!(read == frame);
		}
	}

	#[test]
	fn still_pictures_are_not_animations() {
		assert!(write(&gif(10, 10, &[(RED, 100)])).is_none());
		assert!(write(&gif(10, 10, &[(RED, 100); 5])).is_none());
		for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
			let mut picture = Cursor::new(vec![]);
			image::DynamicImage::new_rgb8(4, 4).write_to(&mut picture, format).unwrap();
			assert!(write(&picture.into_inner()).is_none());
		}
	}

	#[test]
	fn damaged_files_are_played_as_far_as_possible() {
		assert!(convert(b"GIF89a", Cursor::new(vec![])).is_err());
		assert!(convert(b"", Cursor::new(vec![])).is_err());
		let file = gif(60, 60, &moving(10, 100));
		let (_, converted) = write(&file[..file.len() * 2 / 3]).unwrap();
		assert_eq!(converted.first_frame.dimensions(), (SIZE, SIZE));
	}

	#[test]
	fn the_whole_picture_is_shown() {
		for (width, height, empty, edge) in [(300, 100, (72, 5), (1, 72)), (30, 90, (5, 72), (72, 1))] {
			let frames = converted(&gif(width, height, &[(RED, 100), (BLUE, 250)]));
			assert_eq!(frames.iter().map(|(_, delay)| *delay).collect::<Vec<_>>(), [100, 250]);
			for ((frame, _), colour) in frames.iter().zip([RED, BLUE]) {
				assert_eq!(frame.get_pixel(empty.0, empty.1), &CLEAR);
				assert_eq!(frame.get_pixel(edge.0, edge.1), &colour);
				assert_eq!(frame.get_pixel(72, 72), &colour);
			}
		}
	}

	#[test]
	fn soft_edges_stay_soft() {
		// Half of the picture is transparent, and the edge is between two pixels of the result.
		let frame = |colour: Rgba<u8>| RgbaImage::from_fn(200, 200, |x, _| if x < 101 { colour } else { CLEAR });
		let edge = fit(&frame(RED));
		let soft = edge.pixels().filter(|pixel| pixel[3] > 0 && pixel[3] < 255).collect::<Vec<_>>();
		assert!(!soft.is_empty());
		assert!(soft.iter().all(|pixel| pixel[0] > 245), "the edge has a dark border");
	}

	#[test]
	fn transparent_frames_do_not_keep_the_previous_one() {
		assert_eq!(converted(&gif(20, 20, &[(RED, 100), (CLEAR, 100)]))[1].0.get_pixel(50, 50), &CLEAR);
	}

	#[test]
	fn repeated_frames_are_stored_once() {
		let frames = converted(&gif(4, 4, &[(RED, 100), (RED, 100), (BLUE, 100), (BLUE, 50), (RED, 100)]));
		assert_eq!(frames.iter().map(|(_, delay)| *delay).collect::<Vec<_>>(), [200, 150, 100]);
	}

	#[test]
	fn animations_that_are_not_too_fast_keep_all_frames() {
		assert_eq!(delays(20, 30), [30; 20]);
		assert_eq!(delays(20, 40), [40; 20]);
		assert_eq!(delays(5, 1000), [1000; 5]);
	}

	#[test]
	fn fast_animations_are_reduced_evenly() {
		// 50 frames per second are halved, as 30 of them would not be shown for the same time.
		assert_eq!(delays(40, 20), [40; 20]);
	}

	#[test]
	fn frames_are_left_out_without_changing_the_speed() {
		for (rate, expected) in [(24, 24), (25, 25), (30, 30), (33, 33), (40, 30), (50, 25), (60, 30), (75, 25), (90, 30), (120, 30), (144, 28)] {
			let delay = Duration::from_secs_f64(1.0 / rate as f64);
			let mut pace = Pace::default();
			let shown = (0..rate * 10).filter_map(|i| pace.next(delay * i, delay)).collect::<Vec<_>>();
			assert!((shown.len() as i32 - expected * 10).abs() <= 10, "{rate} became {}", shown.len() as f32 / 10.0);
			let gaps = shown.windows(2).map(|pair| pair[1] - pair[0]).collect::<Vec<_>>();
			let (shortest, longest) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
			assert!(*longest - *shortest < Duration::from_millis(1), "{rate} is uneven: {shortest:?} to {longest:?}");
		}
	}

	#[test]
	fn different_delays_can_be_mixed() {
		let source = [20, 100, 20, 20, 500, 20].iter().zip(moving(6, 0)).map(|(delay, (colour, _))| (colour, *delay)).collect::<Vec<_>>();
		let delays = converted(&gif(2, 2, &source)).iter().map(|(_, delay)| *delay).collect::<Vec<_>>();
		assert_eq!(delays.iter().sum::<u128>(), 680);
		assert!(delays[..delays.len() - 1].iter().all(|delay| *delay >= 30), "{delays:?}");
	}

	#[test]
	fn missing_delays_are_the_same_as_in_browsers() {
		assert_eq!(delays(2, 0), [100, 100]);
		assert_eq!(delays(2, 10), [100, 100]);
	}

	#[test]
	fn long_animations_are_cut_off() {
		let frames = delays(50, 2000);
		assert_eq!(frames.iter().sum::<u128>(), MAX_DURATION.as_millis());
	}

	#[test]
	fn the_hash_depends_on_the_frames() {
		let hash = |frames: &[(Rgba<u8>, u64)]| write(&gif(4, 4, frames)).unwrap().1.hash;
		assert_eq!(hash(&[(RED, 100), (BLUE, 100)]), hash(&[(RED, 100), (BLUE, 100)]));
		assert_ne!(hash(&[(RED, 100), (BLUE, 100)]), hash(&[(RED, 100), (BLUE, 110)]));
		assert_ne!(hash(&[(RED, 100), (BLUE, 100)]), hash(&[(BLUE, 100), (RED, 100)]));
	}
}
