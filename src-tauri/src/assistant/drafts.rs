//! Changes that an assistant has prepared, for the user to accept or deny.
//!
//! A draft holds a copy of every profile it changes. The copies are stored as profiles with a reserved ID, so that they can be
//! opened, tried and edited like any other. Accepting a draft copies its edited slots to the profiles they were made for.

use crate::shared::{ActionContext, ActionInstance, Context, DEVICES, DeviceInfo, config_dir};
use crate::store::profiles::{LocksMut, PROFILE_STORES, acquire_locks, acquire_locks_mut, get_device_profiles, get_slot, get_slot_mut, is_hidden_profile, save_profile};
use crate::store::{NotProfile, Store};

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};

/// How long drafts can be restored after they were accepted or denied.
const RETENTION_SECONDS: i64 = 7 * 24 * 60 * 60;

/// A slot of a profile, such as "Keypad.3".
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde_with::SerializeDisplay, serde_with::DeserializeFromStr)]
pub struct Slot {
	pub controller: String,
	pub position: u8,
}

impl std::fmt::Display for Slot {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}.{}", self.controller, self.position)
	}
}

impl std::str::FromStr for Slot {
	type Err = anyhow::Error;
	fn from_str(s: &str) -> Result<Self> {
		let (controller, position) = s.split_once('.').ok_or_else(|| anyhow!("invalid slot"))?;
		Ok(Self {
			controller: controller.to_owned(),
			position: position.parse()?,
		})
	}
}

impl Slot {
	pub fn context(&self, device: &str, profile: &str) -> Context {
		Context {
			device: device.to_owned(),
			profile: profile.to_owned(),
			controller: self.controller.clone(),
			position: self.position,
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
	/// The assistant is still making changes.
	Working,
	/// Waiting for the user to decide.
	Ready,
	Accepted,
	Denied,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DraftProfile {
	/// The profile that the changes are for.
	pub target: String,
	/// The profile that holds the changes.
	pub id: String,
	/// Whether the target did not exist when the draft was made.
	pub new: bool,
	/// Slots that the assistant or the user has edited in the draft.
	#[serde(default)]
	pub edited: BTreeSet<Slot>,
	/// Slots that the user has edited in the draft since the assistant last read it.
	#[serde(default)]
	pub unread: BTreeSet<Slot>,
	/// Slots of the target that the user has edited since the draft was made or accepted.
	#[serde(default)]
	pub target_edited: BTreeSet<Slot>,
	/// Slots that were copied to the target when the draft was accepted.
	#[serde(default)]
	pub accepted: BTreeSet<Slot>,
}

impl DraftProfile {
	/// The profile that holds what the target looked like before the draft was accepted.
	fn backup_id(&self) -> String {
		format!("{}-before", self.id)
	}
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SuggestedPlugin {
	pub id: String,
	pub name: String,
	pub reason: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
	pub id: u32,
	pub title: String,
	pub summary: String,
	/// The name of the app that made the draft.
	pub client: String,
	pub device: String,
	pub status: Status,
	/// Whether the draft was accepted because small changes are allowed, without asking the user.
	#[serde(default)]
	pub automatic: bool,
	/// What the user wants to have changed.
	#[serde(default)]
	pub feedback: Option<String>,
	pub updated: i64,
	pub profiles: Vec<DraftProfile>,
	#[serde(default)]
	pub plugins: Vec<SuggestedPlugin>,
}

impl Draft {
	pub fn is_open(&self) -> bool {
		matches!(self.status, Status::Working | Status::Ready)
	}
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Drafts {
	last_id: u32,
	drafts: Vec<Draft>,
}

impl NotProfile for Drafts {}

// This lock must never be held while waiting for another one, as it is taken while the profile stores are locked.
static DRAFTS: LazyLock<Mutex<Store<Drafts>>> = LazyLock::new(|| Mutex::new(Store::new_concurrent("drafts", &config_dir(), Drafts::default())));

pub fn all() -> Vec<Draft> {
	DRAFTS.lock().unwrap().value.drafts.clone()
}

pub fn get(id: u32) -> Result<Draft> {
	all().into_iter().find(|draft| draft.id == id).ok_or_else(|| anyhow!("there is no draft {id}"))
}

/// Save and let go of the lock, before the UI is told about it.
fn save(store: MutexGuard<Store<Drafts>>) {
	if let Err(error) = store.save() {
		log::error!("Failed to save drafts: {error}");
	}
	drop(store);
	super::notify();
}

pub fn update<T>(id: u32, change: impl FnOnce(&mut Draft) -> T) -> Result<T> {
	let mut store = DRAFTS.lock().unwrap();
	let draft = store.value.drafts.iter_mut().find(|draft| draft.id == id).ok_or_else(|| anyhow!("there is no draft {id}"))?;
	let result = change(draft);
	draft.updated = chrono::Utc::now().timestamp();
	save(store);
	Ok(result)
}

pub fn create(title: String, summary: String, client: String, device: String) -> Draft {
	let mut store = DRAFTS.lock().unwrap();
	store.value.last_id += 1;
	let draft = Draft {
		id: store.value.last_id,
		title,
		summary,
		client,
		device,
		status: Status::Working,
		automatic: false,
		feedback: None,
		updated: chrono::Utc::now().timestamp(),
		profiles: vec![],
		plugins: vec![],
	};
	store.value.drafts.push(draft.clone());
	save(store);
	draft
}

/// Remember that the user has edited a slot, so that a draft does not silently undo it, or an assistant change it back.
pub fn note_user_edit(context: &Context) {
	let slot = Slot {
		controller: context.controller.clone(),
		position: context.position,
	};
	let mut changed = false;
	let mut store = DRAFTS.lock().unwrap();
	for draft in store.value.drafts.iter_mut().filter(|draft| draft.device == context.device && draft.status != Status::Denied) {
		for profile in &mut draft.profiles {
			if profile.id == context.profile {
				changed |= profile.edited.insert(slot.clone());
				changed |= profile.unread.insert(slot.clone());
			} else if profile.target == context.profile {
				changed |= profile.target_edited.insert(slot.clone());
			}
		}
	}
	if changed {
		save(store);
	}
}

pub fn note_rename(device: &str, old_id: &str, new_id: &str) {
	let mut store = DRAFTS.lock().unwrap();
	for draft in store.value.drafts.iter_mut().filter(|draft| draft.device == device) {
		for profile in draft.profiles.iter_mut().filter(|profile| profile.target == old_id) {
			profile.target = new_id.to_owned();
		}
	}
	save(store);
}

/// The profile to open when a key in a draft opens another profile, so that links between the profiles of a draft can be tried.
pub fn resolve_link(device: &str, selected: &str, target: &str) -> Option<String> {
	if !is_hidden_profile(selected) {
		return None;
	}
	let store = DRAFTS.lock().unwrap();
	let draft = store
		.value
		.drafts
		.iter()
		.find(|draft| draft.device == device && draft.profiles.iter().any(|profile| profile.id == selected))?;
	draft.profiles.iter().find(|profile| profile.target == target).map(|profile| profile.id.clone())
}

fn device_info(id: &str) -> Result<DeviceInfo> {
	DEVICES.get(id).map(|device| device.clone()).ok_or_else(|| anyhow!("the device is not connected"))
}

pub fn profile_exists(device: &str, id: &str) -> bool {
	get_device_profiles(device).is_ok_and(|profiles| profiles.iter().any(|profile| profile == id))
}

/// Get the copy of a profile that a draft changes, and create it if there is none yet.
pub async fn open_profile(draft: &Draft, target: &str) -> Result<DraftProfile> {
	if let Some(profile) = draft.profiles.iter().find(|profile| profile.target == target) {
		return Ok(profile.clone());
	}

	let device = device_info(&draft.device)?;
	let profile = DraftProfile {
		target: target.to_owned(),
		id: format!("~draft-{}/{}", draft.id, draft.profiles.len() + 1),
		new: !profile_exists(&draft.device, target),
		edited: BTreeSet::new(),
		unread: BTreeSet::new(),
		target_edited: BTreeSet::new(),
		accepted: BTreeSet::new(),
	};

	let mut locks = acquire_locks_mut().await;
	if profile.new {
		locks.profile_stores.get_profile_store_mut(&device, &profile.id).await?;
	} else {
		// The file is copied, so it has to be up to date.
		locks.profile_stores.get_profile_store_mut(&device, target).await?.save()?;
		locks.profile_stores.rename_profile(&device, target, &profile.id, true).await?;
	}
	drop(locks);

	update(draft.id, |draft| draft.profiles.push(profile.clone()))?;
	Ok(profile)
}

fn images_dir(context: &ActionContext) -> PathBuf {
	config_dir()
		.join("images")
		.join(&context.device)
		.join(&context.profile)
		.join(format!("{}.{}.{}", context.controller, context.position, context.index))
}

/// Change the context of an instance, and copy the images that belong to it.
fn relocate(instance: &mut ActionInstance, destination: &Context) {
	let old_dir = images_dir(&instance.context);
	instance.context = ActionContext::from_context(destination.clone(), instance.context.index);
	let new_dir = images_dir(&instance.context);

	if old_dir != new_dir {
		if old_dir.exists()
			&& let Err(error) = crate::shared::copy_dir(&old_dir, &new_dir)
		{
			log::warn!("Failed to copy images: {error}");
		}
		let relocate_image = |image: &mut String| {
			if let Ok(file) = Path::new(&*image).strip_prefix(&old_dir) {
				*image = new_dir.join(file).to_string_lossy().into_owned();
			}
		};
		for state in &mut instance.states {
			relocate_image(&mut state.image);
			state.image_override.as_mut().map(relocate_image);
		}
	}

	for child in instance.children.iter_mut().flatten() {
		relocate(child, destination);
	}
}

/// Put an instance in a slot, or clear it. Plugins are only told about it if the profile is shown on the device.
pub async fn put_instance(context: &Context, instance: Option<ActionInstance>, locks: &mut LocksMut<'_>) -> Result<()> {
	use crate::events::outbound::will_appear::{will_appear, will_disappear};

	let shown = locks.device_stores.get_selected_profile(&context.device)? == context.profile;
	let slot = get_slot_mut(context, locks).await?;
	let old = std::mem::replace(slot, instance.clone());

	if shown && let Some(old) = &old {
		let _ = will_disappear(old, true).await;
		for child in old.children.iter().flatten() {
			let _ = will_disappear(child, false).await;
		}
	}
	if shown && let Some(new) = &instance {
		let _ = will_appear(new).await;
		for child in new.children.iter().flatten() {
			let _ = will_appear(child).await;
		}
	}

	save_profile(&context.device, &context.profile, locks).await
}

/// Copy a slot to another profile, in place of what is there.
pub async fn copy_slot(source: &Context, destination: &Context, locks: &mut LocksMut<'_>) -> Result<()> {
	let mut instance = get_slot_mut(source, locks).await?.clone();
	if let Some(old) = get_slot_mut(destination, locks).await? {
		let _ = std::fs::remove_dir_all(images_dir(&old.context));
		for child in old.children.iter().flatten() {
			let _ = std::fs::remove_dir_all(images_dir(&child.context));
		}
	}
	if let Some(instance) = &mut instance {
		relocate(instance, destination);
	}
	put_instance(destination, instance, locks).await
}

/// Prepare a copy of an instance for another slot. Its images are read now, as their files may be replaced before it is used.
pub fn detach(instance: &mut ActionInstance, destination: &Context) {
	let images_dir = images_dir(&instance.context);
	let read_image = |image: &mut String| {
		if Path::new(&*image).starts_with(&images_dir)
			&& let Ok(data) = crate::events::frontend::image_data_url(Path::new(&*image))
		{
			*image = data;
		}
	};
	for state in &mut instance.states {
		read_image(&mut state.image);
		state.image_override.as_mut().map(read_image);
	}
	instance.context = ActionContext::from_context(destination.clone(), instance.context.index);
	for child in instance.children.iter_mut().flatten() {
		detach(child, destination);
	}
}

/// The contents of an image, which is stored as a file or a data URL.
fn image_contents(image: &str) -> Vec<u8> {
	use base64::Engine;
	if let Some((_, data)) = image.strip_prefix("data:").and_then(|url| url.split_once(";base64,"))
		&& let Ok(data) = base64::engine::general_purpose::STANDARD.decode(data)
	{
		return data;
	}
	std::fs::read(image).unwrap_or_else(|_| image.as_bytes().to_vec())
}

/// Whether two instances do the same and look the same. What a plugin currently shows on them is ignored.
fn is_same(a: &Option<ActionInstance>, b: &Option<ActionInstance>) -> bool {
	let (a, b) = match (a, b) {
		(None, None) => return true,
		(Some(a), Some(b)) => (a, b),
		_ => return false,
	};
	let same_image = |a: &Option<String>, b: &Option<String>| match (a, b) {
		(Some(a), Some(b)) => a == b || image_contents(a) == image_contents(b),
		(a, b) => a == b,
	};
	let look = |state: &crate::shared::ActionState| {
		(
			state.image_scale,
			state.background_colour.clone(),
			state.text_override.clone().unwrap_or_default(),
			state.show,
			state.colour.clone(),
			state.alignment.clone(),
			(state.family.clone(), state.style.clone(), state.size.0, state.underline),
			(state.stroke_size.0, state.stroke_colour.clone()),
		)
	};
	let children = |instance: &ActionInstance| instance.children.iter().flatten().cloned().map(Some).collect::<Vec<_>>();
	let (children_a, children_b) = (children(a), children(b));

	a.action.uuid == b.action.uuid
		&& a.settings == b.settings
		&& a.states.len() == b.states.len()
		&& a.states.iter().zip(&b.states).all(|(a, b)| same_image(&a.image_override, &b.image_override) && look(a) == look(b))
		&& children_a.len() == children_b.len()
		&& children_a.iter().zip(&children_b).all(|(a, b)| is_same(a, b))
}

/// A slot that would change if a draft was accepted.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
	/// The profile that the change is for.
	pub target: String,
	pub slot: Slot,
	/// Whether the user has edited the same slot of that profile in the meantime.
	#[serde(default)]
	pub conflict: bool,
}

pub async fn changes(draft: &Draft) -> Result<Vec<Change>> {
	let device = device_info(&draft.device)?;
	let locks = acquire_locks().await;
	let mut changes = vec![];
	for profile in &draft.profiles {
		let current = locks.profile_stores.read_profile(&device, &profile.target).ok();
		for slot in &profile.edited {
			let new = get_slot(&slot.context(&device.id, &profile.id), &locks).await?;
			let old = current.as_ref().and_then(|current| {
				let slots = match slot.controller.as_str() {
					"Encoder" => &current.sliders,
					"Infobar" => &current.infobars,
					_ => &current.keys,
				};
				slots.get(slot.position as usize).cloned().flatten()
			});
			if !is_same(new, &old) {
				changes.push(Change {
					target: profile.target.clone(),
					slot: slot.clone(),
					conflict: profile.target_edited.contains(slot),
				});
			}
		}
	}
	Ok(changes)
}

/// Copy the given changes of a draft to the profiles they are for.
pub async fn accept(id: u32, chosen: &[Change], automatic: bool) -> Result<()> {
	let draft = get(id)?;
	if !draft.is_open() {
		bail!("draft {id} is not open");
	}
	let device = device_info(&draft.device)?;

	let mut locks = acquire_locks_mut().await;
	let mut accepted = vec![];
	for profile in &draft.profiles {
		let slots = chosen
			.iter()
			.filter(|change| change.target == profile.target)
			.map(|change| change.slot.clone())
			.collect::<BTreeSet<_>>();
		if slots.iter().any(|slot| !profile.edited.contains(slot)) {
			bail!("draft {id} does not change one of the given slots");
		}
		if !slots.is_empty() {
			let backup = profile.backup_id();
			locks.profile_stores.delete_profile(&device.id, &backup);
			for slot in &slots {
				let target = slot.context(&device.id, &profile.target);
				copy_slot(&target, &slot.context(&device.id, &backup), &mut locks).await?;
				copy_slot(&slot.context(&device.id, &profile.id), &target, &mut locks).await?;
			}
		}
		accepted.push(slots);
	}
	drop(locks);

	update(id, |draft| {
		draft.status = Status::Accepted;
		draft.automatic = automatic;
		draft.feedback = None;
		for (profile, slots) in draft.profiles.iter_mut().zip(accepted) {
			// Slots that the user has kept stay marked, in case the draft is opened again.
			profile.target_edited.retain(|slot| !slots.contains(slot));
			profile.accepted = slots;
		}
	})?;
	super::notify_profiles();
	Ok(())
}

/// Put back what a draft has replaced. Slots that the user has edited since then are left as they are, and counted.
pub async fn undo(id: u32) -> Result<usize> {
	let draft = get(id)?;
	if draft.status != Status::Accepted {
		bail!("draft {id} was not accepted");
	}
	let device = device_info(&draft.device)?;

	let mut kept = 0;
	let mut locks = acquire_locks_mut().await;
	for profile in &draft.profiles {
		for slot in &profile.accepted {
			if profile.target_edited.contains(slot) {
				kept += 1;
				continue;
			}
			copy_slot(&slot.context(&device.id, &profile.backup_id()), &slot.context(&device.id, &profile.target), &mut locks).await?;
		}

		if profile.new && locks.device_stores.get_selected_profile(&device.id)? != profile.target {
			let target = &locks.profile_stores.get_profile_store_mut(&device, &profile.target).await?.value;
			if target.keys.iter().chain(&target.sliders).chain(&target.infobars).all(Option::is_none) {
				locks.profile_stores.delete_profile(&device.id, &profile.target);
			}
		}
	}
	drop(locks);

	update(id, |draft| {
		draft.status = Status::Ready;
		draft.automatic = false;
		for profile in &mut draft.profiles {
			profile.accepted.clear();
		}
	})?;
	super::notify_profiles();
	Ok(kept)
}

/// Delete drafts that were accepted or denied a while ago.
pub async fn clean_up() {
	let expired = chrono::Utc::now().timestamp() - RETENTION_SECONDS;
	for draft in all().into_iter().filter(|draft| !draft.is_open() && draft.updated < expired) {
		let profiles = draft.profiles.iter().flat_map(|profile| [profile.id.clone(), profile.backup_id()]).collect::<Vec<_>>();
		let selected = crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(&draft.device);
		if selected.is_ok_and(|selected| profiles.contains(&selected)) {
			continue;
		}

		let mut profile_stores = PROFILE_STORES.write().await;
		for profile in &profiles {
			profile_stores.delete_profile(&draft.device, profile);
		}
		drop(profile_stores);
		let mut store = DRAFTS.lock().unwrap();
		store.value.drafts.retain(|other| other.id != draft.id);
		save(store);
	}
}
