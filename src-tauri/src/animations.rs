//! Plays animated pictures on the keys of devices.
//!
//! The window cannot do this itself, as its timers are slowed down while it is hidden. It describes how a key looks instead,
//! and the frames are drawn here for as long as the key shows them.
//!
//! Each animation has a thread of its own. The timers of the async runtime are only accurate to about 16 ms on Windows, which is
//! half of the time that a frame is shown for, while threads can sleep precisely.
//!
//! Converting frames is most of the work, so those of a short animation are kept as they were sent to the device. Once it has
//! been played, nothing has to be decoded or drawn until the key looks different. Otherwise, only one frame is in memory at a time.

use crate::animated_pictures::{SIZE, convert};
use crate::encoder_layouts::generate_encoder_image;
use crate::events::outbound::devices::{Frame, Picture, encode_frame, key_size, send_frame, send_image};
use crate::key_drawing::{Animation, Look};
use crate::shared::{Context, DEVICES};

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Seek};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use dashmap::DashMap;
use image::RgbaImage;
use image_webp::WebPDecoder;
use tokio::runtime::Handle;
use tokio::sync::Mutex;

/// An animation that is further behind than this, such as after the computer has slept, goes on from where it was.
const MAX_LAG: Duration = Duration::from_millis(500);
/// How often an animation checks whether its device is still asleep.
const SLEEP_INTERVAL: Duration = Duration::from_millis(250);
/// How long to wait after a frame could not be sent.
const RETRY_INTERVAL: Duration = Duration::from_millis(100);
/// Animations with more frames than this are converted each time. It limits how much memory is used, and how many frames have to
/// be decoded at once to go on from the same place when a key looks different.
const MAX_KEPT_FRAMES: usize = 150;
/// How often it is logged that frames were skipped.
const REPORT_INTERVAL: Duration = Duration::from_secs(60);

trait Source: BufRead + Seek + Send {}
impl<T: BufRead + Seek + Send> Source for T {}

/// Reads an animation frame by frame, over and over again. Frames are only decoded if they are needed.
struct Reader {
	decoder: WebPDecoder<Box<dyn Source>>,
	/// The frame that was decoded last.
	frame: RgbaImage,
	/// How many frames were decoded since the start of the animation.
	decoded: usize,
	/// The number of the current frame.
	position: usize,
	/// How long the frames are shown for, as far as they are known.
	delays: Vec<Duration>,
}

impl Reader {
	/// Returns nothing if the picture does not move.
	fn open(source: &str) -> Result<Option<Self>> {
		let source: Box<dyn Source> = if crate::pictures::is_animation(source) {
			Box::new(BufReader::with_capacity(16 * 1024, File::open(source)?))
		} else {
			// Animations from earlier versions are converted each time, as they are small.
			let picture = if source.starts_with("data:") {
				crate::pictures::decode_data_url(source)?
			} else {
				std::fs::read(source)?
			};
			let mut converted = Cursor::new(vec![]);
			if convert(&picture, &mut converted)?.is_none() {
				return Ok(None);
			}
			converted.set_position(0);
			Box::new(converted)
		};

		let decoder = WebPDecoder::new(source)?;
		if !decoder.is_animated() || !decoder.has_alpha() || decoder.dimensions() != (SIZE, SIZE) || decoder.num_frames() == 0 {
			bail!("the animation has an unexpected format");
		}
		let frame = RgbaImage::new(SIZE, SIZE);
		Ok(Some(Self {
			// The first frame comes next.
			position: decoder.num_frames() as usize - 1,
			decoder,
			frame,
			decoded: 0,
			delays: vec![],
		}))
	}

	fn len(&self) -> usize {
		self.decoder.num_frames() as usize
	}

	/// Goes on to the next frame, and returns how long it is shown for.
	fn advance(&mut self) -> Result<Duration> {
		self.position = (self.position + 1) % self.len();
		if self.position == self.delays.len() {
			self.decode()?;
		}
		Ok(self.delays[self.position])
	}

	/// The current frame.
	fn frame(&mut self) -> Result<&RgbaImage> {
		self.decode()?;
		Ok(&self.frame)
	}

	/// Decodes everything up to the current frame, as each one only contains what has changed.
	fn decode(&mut self) -> Result<()> {
		if self.decoded > self.position + 1 {
			self.decoder.reset_animation();
			self.decoded = 0;
		}
		while self.decoded <= self.position {
			let delay = self.decoder.read_frame(&mut self.frame)?;
			if self.decoded == self.delays.len() {
				// A damaged file must not keep the thread busy.
				self.delays.push(Duration::from_millis(delay.max(10).into()));
			}
			self.decoded += 1;
		}
		Ok(())
	}
}

/// Decides when frames are shown. Those that are too late are skipped, so that a slow device does not slow an animation down.
struct Clock {
	/// When the next frame starts.
	next: Instant,
}

impl Clock {
	/// Goes on to the frame that is shown at the given time, and returns how many were skipped.
	fn advance(&mut self, now: Instant, mut advance: impl FnMut() -> Result<Duration>) -> Result<u32> {
		if now.saturating_duration_since(self.next) > MAX_LAG {
			self.next = now;
		}
		let mut skipped = 0;
		loop {
			self.next += advance()?;
			if self.next > now {
				return Ok(skipped);
			}
			skipped += 1;
		}
	}
}

struct Player {
	source: String,
	look: Look,
	/// Missing until it has been opened.
	reader: Option<Reader>,
	/// The frames that were sent with the current look, by their number.
	kept: Vec<Option<Frame>>,
}

impl Player {
	fn new(source: String, look: Look) -> Self {
		Self {
			source,
			look,
			reader: None,
			kept: vec![],
		}
	}

	fn set_look(&mut self, look: Look) {
		self.look = look;
		self.kept.clear();
	}

	/// The current frame as it is sent to the device. Returns nothing if there is none yet, or if the device is not connected.
	fn frame(&mut self, encode: impl FnOnce(RgbaImage) -> Result<Option<Frame>>) -> Result<Option<Frame>> {
		let Some(reader) = &mut self.reader else { return Ok(None) };
		let position = reader.position;
		if let Some(Some(frame)) = self.kept.get(position) {
			return Ok(Some(frame.clone()));
		}
		let frame = encode(self.look.draw(reader.frame()?))?;
		if reader.len() <= MAX_KEPT_FRAMES {
			self.kept.resize(reader.len(), None);
			self.kept[position] = frame.clone();
		}
		Ok(frame)
	}
}

/// What a slot of a device shows. It is locked while an image is sent, so that a late frame never replaces a newer image.
#[derive(Default)]
struct Slot {
	player: Option<Player>,
	/// Changes whenever another animation or none is shown, which ends the thread of the previous one.
	generation: u64,
	/// The number of the latest change, so that an older one that took longer to draw does not replace it.
	change: u64,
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

/// Shows an image in a slot in place of what it has shown so far. If there is an animation, the image is only shown until its first frame is known.
pub async fn show(context: Context, image: Option<String>, animation: Option<Animation>) -> Result<()> {
	static NEXT_CHANGE: AtomicU64 = AtomicU64::new(1);
	let change = NEXT_CHANGE.fetch_add(1, Ordering::Relaxed);
	let picture = match image {
		// Drawing a dial needs the profiles. Whoever has locked them may be waiting for the slot, so this is done before it is locked.
		Some(image) if context.controller == "Encoder" => Some(Picture::Drawn(generate_encoder_image(&context, &crate::pictures::decode_data_url(&image)?).await?)),
		image => image.map(Picture::Encoded),
	};

	let slot_lock = slot(&context);
	let mut slot = slot_lock.lock().await;
	if change < slot.change {
		return Ok(());
	}
	slot.change = change;

	let Some(animation) = animation.filter(|_| picture.is_some() && is_supported(&context)) else {
		slot.stop();
		return send_image(&context, picture).await;
	};
	let look = match Look::new(&animation, key_size(&context.device)) {
		Ok(look) => look,
		Err(error) => {
			slot.stop();
			log::warn!("Failed to read the look of an animated key: {error}");
			return send_image(&context, picture).await;
		}
	};

	// The animation goes on if only something else has changed, such as the title or whether the key is pressed.
	if let Some(player) = slot.player.as_mut().filter(|player| player.source == animation.source) {
		player.set_look(look);
		let Some(reader) = &mut player.reader else { return send_image(&context, picture).await };
		let frame = encode_frame(&context.device, player.look.draw(reader.frame()?)).await?;
		return match frame {
			Some(frame) => send_frame(&context, frame).await,
			None => Ok(()),
		};
	}

	slot.stop();
	let generation = slot.generation;
	slot.player = Some(Player::new(animation.source.clone(), look));
	let (thread_context, thread_slot, runtime) = (context.clone(), slot_lock.clone(), Handle::current());
	let thread = std::thread::Builder::new().name("animation".to_owned()).spawn(move || {
		let encode = |frame| runtime.block_on(encode_frame(&thread_context.device, frame));
		let send = |frame| runtime.block_on(send_frame(&thread_context, frame));
		if let Err(error) = play(&thread_context, &thread_slot, generation, &animation.source, encode, send) {
			log::warn!("Failed to play an animated picture: {error}");
		}
	});
	if let Err(error) = thread {
		log::warn!("Failed to start an animation: {error}");
	}
	send_image(&context, picture).await
}

fn play(context: &Context, slot: &Mutex<Slot>, generation: u64, source: &str, encode: impl Fn(RgbaImage) -> Result<Option<Frame>>, send: impl Fn(Frame) -> Result<()>) -> Result<()> {
	let Some(mut reader) = Reader::open(source)? else { return Ok(()) };
	let first_delay = reader.advance()?;
	let mut opened = Some(reader);

	let mut clock = Clock { next: Instant::now() };
	let (mut shown, mut skipped, mut reported) = (0, 0, Instant::now());
	let mut is_failing = false;
	loop {
		let is_asleep = crate::device_sleep::is_device_sleeping(&context.device);
		{
			let mut slot = slot.blocking_lock();
			if slot.generation != generation {
				return Ok(());
			}
			let Some(player) = &mut slot.player else { return Ok(()) };
			if let Some(opened) = opened.take() {
				player.reader = Some(opened);
				clock.next += first_delay;
			} else if !is_asleep && let Some(reader) = &mut player.reader {
				skipped += clock.advance(Instant::now(), || reader.advance())?;
			}
			// Nobody can see the keys of a sleeping device.
			if !is_asleep {
				let result = player.frame(&encode).and_then(|frame| frame.map_or(Ok(()), &send));
				// The animation goes on in any case. It is stopped if the device is unplugged.
				if let Err(error) = &result
					&& !is_failing
				{
					log::warn!("Failed to send a frame of an animated picture, trying again: {error}");
				}
				is_failing = result.is_err();
			}
		}

		if is_asleep || is_failing {
			std::thread::sleep(if is_asleep { SLEEP_INTERVAL } else { RETRY_INTERVAL });
			clock.next = Instant::now();
			continue;
		}
		shown += 1;
		if reported.elapsed() > REPORT_INTERVAL {
			if skipped > 0 {
				log::info!(
					"Key {} of {} skipped {skipped} of {} frames, as the device or the computer was too slow",
					context.position + 1,
					context.device,
					shown + skipped
				);
			}
			(shown, skipped, reported) = (0, 0, Instant::now());
		}
		std::thread::sleep(clock.next.saturating_duration_since(Instant::now()));
	}
}

/// Stops the animation of a slot, and leaves its last frame there.
pub async fn stop(context: &Context) {
	slot(context).lock().await.stop();
}

/// Stops the animations of a device, or of all devices. No more frames are sent once this returns.
pub async fn stop_all(device: Option<&str>) {
	for slot in slots(|(id, ..)| device.is_none_or(|device| id == device)) {
		slot.lock().await.stop();
	}
}

/// Stops the animations that are read from files in a directory, which can not be deleted on Windows until they are closed.
pub async fn close_files(directory: &Path) {
	for slot in slots(|_| true) {
		let mut slot = slot.lock().await;
		if slot.player.as_ref().is_some_and(|player| Path::new(&player.source).starts_with(directory)) {
			slot.stop();
		}
	}
}

fn slots(filter: impl Fn(&SlotKey) -> bool) -> Vec<Arc<Mutex<Slot>>> {
	SLOTS.iter().filter(|entry| filter(entry.key())).map(|entry| entry.value().clone()).collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::animated_pictures::tests::{BLUE, RED, gif};

	const FRAME: Duration = Duration::from_millis(40);

	fn url(frames: &[(image::Rgba<u8>, u64)]) -> String {
		use base64::Engine;
		format!("data:image/gif;base64,{}", base64::engine::general_purpose::STANDARD.encode(gif(8, 8, frames)))
	}

	/// Converts a frame to the colour in its middle.
	fn middle(frame: RgbaImage) -> Result<Option<Frame>> {
		Ok(Some(Frame::Encoded(frame.get_pixel(50, 50).0.into())))
	}

	fn colour(frame: &Frame) -> [u8; 4] {
		match frame {
			Frame::Encoded(bytes) => bytes[..].try_into().unwrap(),
			Frame::Url(_) => panic!("it is not a colour"),
		}
	}

	#[test]
	fn animations_are_repeated() {
		let mut reader = Reader::open(&url(&[(RED, 100), (BLUE, 200)])).unwrap().unwrap();
		for _ in 0..3 {
			assert_eq!(reader.advance().unwrap(), Duration::from_millis(100));
			assert_eq!(reader.frame().unwrap().get_pixel(70, 70), &RED);
			assert_eq!(reader.advance().unwrap(), Duration::from_millis(200));
			assert_eq!(reader.frame().unwrap().get_pixel(70, 70), &BLUE);
		}
	}

	#[test]
	fn frames_are_shown_at_the_right_time() {
		let start = Instant::now();
		let mut clock = Clock { next: start };
		for i in 0..100 {
			// Threads always wake up a little too late, which must not add up.
			let now = start + FRAME * i + Duration::from_millis(3);
			assert_eq!(clock.advance(now, || Ok(FRAME)).unwrap(), 0);
			assert_eq!(clock.next, start + FRAME * (i + 1));
		}
	}

	#[test]
	fn late_frames_are_skipped() {
		let start = Instant::now();
		let mut clock = Clock { next: start };
		let mut frame = 0;
		// Each frame takes three times as long to send as it is shown for.
		for i in 0..10 {
			clock
				.advance(start + FRAME * 3 * i, || {
					frame += 1;
					Ok(FRAME)
				})
				.unwrap();
			assert_eq!(frame, 3 * i + 1, "it does not keep its speed");
		}
	}

	#[test]
	fn animations_go_on_after_a_long_pause() {
		let start = Instant::now();
		let mut clock = Clock { next: start };
		let later = start + Duration::from_secs(3600);
		assert_eq!(clock.advance(later, || Ok(FRAME)).unwrap(), 0);
		assert_eq!(clock.next, later + FRAME);
	}

	#[test]
	fn skipped_frames_are_only_decoded_if_they_are_needed() {
		let colours = (0..10).map(|i| image::Rgba([i * 20, 255, 0, 255])).collect::<Vec<_>>();
		let mut reader = Reader::open(&url(&colours.iter().map(|colour| (*colour, 50)).collect::<Vec<_>>())).unwrap().unwrap();
		// The delays are known after the first round.
		for _ in 0..10 {
			reader.advance().unwrap();
		}
		for steps in [1, 4, 9, 10, 13] {
			let (position, decoded) = (reader.position, reader.decoded);
			for _ in 0..steps {
				assert_eq!(reader.advance().unwrap(), Duration::from_millis(50));
			}
			assert_eq!(reader.decoded, decoded);
			assert_eq!(reader.frame().unwrap().get_pixel(70, 70), &colours[(position + steps) % 10]);
		}
	}

	#[test]
	fn frames_are_converted_once_for_each_look() {
		let look = |background: &str| {
			let description = serde_json::json!({ "source": "", "overlay": null, "background": background, "scale": 50, "x": 0.0, "y": 0.0, "rotation": 0, "pressed": false });
			Look::new(&serde_json::from_value(description).unwrap(), 96).unwrap()
		};
		let mut player = Player::new(url(&[(RED, 50), (BLUE, 50)]), look("#000000"));
		player.reader = Reader::open(&player.source).unwrap();
		let converted = std::cell::Cell::new(0);
		let play = |player: &mut Player, x: u32| {
			player.reader.as_mut().unwrap().advance().unwrap();
			let frame = player.frame(|key| {
				converted.set(converted.get() + 1);
				Ok(Some(Frame::Encoded(key.get_pixel(x, 50).0.into())))
			});
			colour(&frame.unwrap().unwrap())
		};
		for _ in 0..5 {
			assert_eq!([play(&mut player, 50), play(&mut player, 50)], [RED.0, BLUE.0]);
		}
		assert_eq!(converted.get(), 2);

		// It goes on from the same place when the key looks different.
		play(&mut player, 50);
		player.set_look(look("#00FF00"));
		assert_eq!(play(&mut player, 50), BLUE.0);
		assert_eq!(play(&mut player, 2), [0, 255, 0, 255]);
		assert_eq!(converted.get(), 4);
	}

	#[test]
	fn animations_go_on_after_frames_could_not_be_sent() {
		use std::sync::mpsc::channel;
		let context = Context {
			device: "no-device".to_owned(),
			profile: "Default".to_owned(),
			controller: "Keypad".to_owned(),
			position: 0,
		};
		let source = url(&[(RED, 30), (BLUE, 30)]);
		let description = serde_json::json!({ "source": source, "overlay": null, "background": "#000000", "scale": 100, "x": 0.0, "y": 0.0, "rotation": 0, "pressed": false });
		let look = Look::new(&serde_json::from_value(description).unwrap(), 96).unwrap();
		let slot = Arc::new(Mutex::new(Slot::default()));
		slot.blocking_lock().player = Some(Player::new(source.clone(), look));

		let (sender, frames) = channel();
		let thread_slot = slot.clone();
		let thread = std::thread::spawn(move || {
			let attempts = std::cell::Cell::new(0);
			play(&context, &thread_slot, 0, &source, middle, |frame| {
				attempts.set(attempts.get() + 1);
				// It works at first, fails a few times in a row, and works again.
				if (4..8).contains(&attempts.get()) {
					bail!("the transfer was aborted");
				}
				Ok(sender.send(colour(&frame))?)
			})
		});
		let shown = (0..20).map(|_| frames.recv_timeout(Duration::from_secs(5)).expect("the animation has stopped")).collect::<Vec<_>>();
		assert!(shown[10..].windows(2).all(|pair| pair[0] != pair[1]), "it does not move: {shown:?}");

		// It still ends once the key shows something else.
		slot.blocking_lock().stop();
		thread.join().unwrap().unwrap();
	}

	/// Sending works from the thread of an animation, although the device library expects to be called by the async runtime.
	#[test]
	fn threads_can_use_the_runtime() {
		let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
		let handle = runtime.handle().clone();
		let slot = Arc::new(Mutex::new(1));
		let thread = std::thread::spawn(move || {
			let slot = slot.blocking_lock();
			handle.block_on(async { tokio::task::block_in_place(|| *slot) })
		});
		assert_eq!(thread.join().unwrap(), 1);
	}
}
