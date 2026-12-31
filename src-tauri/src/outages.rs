//! Bridges moments in which a device does not accept anything.
//!
//! The operating system can abort a transfer although the device is still there, for example if its USB port is reset. Nothing is
//! sent to the device until it accepts images again, and everything it should show is sent once more then.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;

const FIRST_DELAY: Duration = Duration::from_millis(50);
const LONGEST_DELAY: Duration = Duration::from_secs(1);
/// An outage that starts this soon after the previous one is treated as a part of it, so it is not tried again at once.
const SETTLED_AFTER: Duration = Duration::from_secs(10);

/// How often input can fail to be read before a device is treated as unplugged.
const MAX_FAILURES: u32 = 10;
/// How long to wait after input could not be read.
pub const READ_DELAY: Duration = Duration::from_millis(100);
/// Failures that are further apart than this do not belong together.
const FAILURES_EXPIRE_AFTER: Duration = Duration::from_secs(5);

struct Outage {
	/// How long to wait before the next attempt.
	delay: Duration,
	/// When the device has last accepted something again, or nothing if it still does not.
	ended: Option<Instant>,
}

static OUTAGES: LazyLock<DashMap<String, Outage>> = LazyLock::new(DashMap::new);

/// Whether sending to a device is of no use at the moment. What it should show is sent once the outage is over.
pub fn is_out(device: &str) -> bool {
	OUTAGES.get(device).is_some_and(|outage| outage.ended.is_none())
}

pub enum Attempt {
	Succeeded,
	Failed,
	/// The device is not connected any more.
	Gone,
}

/// Remember that a device does not accept anything. Returns how long to wait before trying again, or nothing if that is known already.
pub fn start(device: &str) -> Option<Duration> {
	let mut outage = OUTAGES.entry(device.to_owned()).or_insert(Outage {
		delay: FIRST_DELAY,
		ended: Some(Instant::now()),
	});
	let ended = outage.ended.take()?;
	outage.delay = if ended.elapsed() < SETTLED_AFTER { (outage.delay * 2).min(LONGEST_DELAY) } else { FIRST_DELAY };
	Some(outage.delay)
}

/// Keep trying until a device accepts images again. Returns false if it was unplugged.
pub async fn wait_until_over<F>(device: &str, mut delay: Duration, mut attempt: impl FnMut() -> F) -> bool
where
	F: Future<Output = Attempt>,
{
	loop {
		tokio::time::sleep(delay).await;
		match attempt().await {
			Attempt::Succeeded => {
				if let Some(mut outage) = OUTAGES.get_mut(device) {
					outage.ended = Some(Instant::now());
					outage.delay = delay;
				}
				return true;
			}
			Attempt::Failed => delay = (delay * 2).min(LONGEST_DELAY),
			Attempt::Gone => {
				OUTAGES.remove(device);
				return false;
			}
		}
	}
}

/// Counts how often input could not be read. The operating system may abort that as well.
#[derive(Default)]
pub struct ReadFailures {
	count: u32,
	last: Option<Instant>,
}

impl ReadFailures {
	/// Returns whether the device has to be treated as unplugged.
	pub fn add(&mut self, now: Instant) -> bool {
		if self.last.is_none_or(|last| now.duration_since(last) > FAILURES_EXPIRE_AFTER) {
			self.count = 0;
		}
		self.last = Some(now);
		self.count += 1;
		self.count >= MAX_FAILURES
	}

	pub fn is_first(&self) -> bool {
		self.count == 1
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	use std::sync::atomic::{AtomicU32, Ordering};

	#[tokio::test]
	async fn devices_are_tried_until_they_accept_images_again() {
		let attempts = AtomicU32::new(0);
		let ended = wait_until_over("recovers", start("recovers").unwrap(), || async {
			assert!(is_out("recovers"));
			match attempts.fetch_add(1, Ordering::Relaxed) {
				0..3 => Attempt::Failed,
				_ => Attempt::Succeeded,
			}
		});
		assert!(ended.await);
		assert_eq!(attempts.load(Ordering::Relaxed), 4);
		assert!(!is_out("recovers"));
	}

	#[tokio::test]
	async fn an_outage_is_only_handled_once() {
		// All keys notice it at the same time.
		let handled = std::thread::scope(|scope| {
			let keys = (0..8).map(|_| scope.spawn(|| start("many-keys").is_some())).collect::<Vec<_>>();
			keys.into_iter().map(|key| key.join().unwrap()).filter(|handled| *handled).count()
		});
		assert_eq!(handled, 1);
		assert!(is_out("many-keys"));
	}

	#[tokio::test]
	async fn unplugged_devices_are_forgotten() {
		assert!(!wait_until_over("unplugged", start("unplugged").unwrap(), || async { Attempt::Gone }).await);
		assert!(!is_out("unplugged"));
		assert!(!OUTAGES.contains_key("unplugged"));
	}

	#[tokio::test]
	async fn repeated_outages_are_not_tried_again_at_once() {
		let mut delays = vec![];
		for _ in 0..4 {
			let delay = start("repeated").unwrap();
			assert!(wait_until_over("repeated", delay, || async { Attempt::Succeeded }).await);
			delays.push(delay);
		}
		assert!(delays[3] > delays[0] * 2, "{delays:?}");
	}

	#[test]
	fn single_read_failures_do_not_unplug_a_device() {
		let start = Instant::now();
		let mut failures = ReadFailures::default();
		// Some of them over a long time are not a reason to give up.
		for minute in 0..100 {
			assert!(!failures.add(start + Duration::from_secs(60 * minute)));
			assert!(failures.is_first());
		}
		// An unplugged device can not be read at all.
		let start = start + Duration::from_secs(100_000);
		let given_up = (0..).find(|i| failures.add(start + READ_DELAY * *i)).unwrap();
		assert_eq!(given_up, MAX_FAILURES - 1);
	}
}
