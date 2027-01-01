use super::Store;
use super::pages::{self, Profiles, SavedProfiles};

use crate::shared::{ActionInstance, DEVICES, DeviceInfo, Profile, config_dir, copy_dir, initialise_encoder_layout};

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, anyhow};
use serde::{Deserialize, Serialize};
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// The ID of a profile as a part of a path, as IDs always have a forward slash between the folder and the name.
fn native_path(id: &str) -> String {
	id.replace('/', std::path::MAIN_SEPARATOR_STR)
}

pub struct ProfileStores {
	stores: HashMap<String, Store<Profile>>,
}

impl ProfileStores {
	fn canonical_id(device: &str, id: &str) -> String {
		PathBuf::from(device).join(native_path(id)).to_str().unwrap().to_owned()
	}

	pub fn get_profile_store(&self, device: &DeviceInfo, id: &str) -> Result<&Store<Profile>, anyhow::Error> {
		self.stores.get(&Self::canonical_id(&device.id, id)).ok_or_else(|| anyhow!("profile not found"))
	}

	/// Unlike `get_profile_store_mut`, this does not create a profile again that was deleted in the meantime.
	async fn get_existing_store_mut(&mut self, device: &str, id: &str) -> Result<&mut Store<Profile>, anyhow::Error> {
		if !self.stores.contains_key(&Self::canonical_id(device, id)) && !profile_exists(device, id) {
			return Err(anyhow!("profile not found"));
		}
		let device = DEVICES.get(device).map(|device| device.clone()).ok_or_else(|| anyhow!("device not found"))?;
		self.get_profile_store_mut(&device, id).await
	}

	/// Loads a profile if it is not loaded yet, and creates it if it does not exist.
	pub async fn get_profile_store_mut(&mut self, device: &DeviceInfo, id: &str) -> Result<&mut Store<Profile>, anyhow::Error> {
		let canonical_id = Self::canonical_id(&device.id, id);
		if self.stores.contains_key(&canonical_id) {
			Ok(self.stores.get_mut(&canonical_id).unwrap())
		} else {
			let default = Profile {
				id: id.to_owned(),
				keys: Vec::new(),
				sliders: Vec::new(),
				infobars: Vec::new(),

				stale: false,
			};

			let mut store = Store::new(&canonical_id, &config_dir().join("profiles"), default).context(format!("Failed to create store for profile {}", canonical_id))?;
			store.value.keys.resize((device.rows * device.columns + device.touchpoints) as usize, None);
			store.value.sliders.resize(device.encoders as usize, None);
			store.value.infobars.resize(device.infobars as usize, None);

			let categories = crate::shared::CATEGORIES.read().await;
			let actions = categories.values().flat_map(|v| v.actions.iter()).collect::<Vec<_>>();
			let plugins_dir = config_dir().join("plugins");
			let registered = crate::events::registered_plugins().await;
			let keep_instance = |instance: &ActionInstance| -> bool {
				instance.action.plugin == "opendeck"
					|| (plugins_dir.join(&instance.action.plugin).exists() && (!registered.contains(&instance.action.plugin) || actions.iter().any(|v| v.uuid == instance.action.uuid)))
			};
			for slot in store.value.keys.iter_mut().chain(store.value.sliders.iter_mut()).chain(store.value.infobars.iter_mut()) {
				if let Some(instance) = slot {
					if !keep_instance(instance) {
						*slot = None;
					} else if let Some(children) = &mut instance.children {
						children.retain_mut(|child| keep_instance(child));
					}
				}
			}

			// We need to populate instances from a profile without encoders or without parsed layouts with them
			for instance in store.value.sliders.iter_mut().flatten() {
				// Populate encoder data using the manifest action if missing
				if instance.action.encoder.is_none()
					&& let Some(action) = actions.iter().find(|a| a.uuid == *instance.action.uuid)
				{
					instance.action.encoder = action.encoder.clone();
				}

				// Load encoder layout if not yet parsed
				let _ = initialise_encoder_layout(&mut instance.action, None);
			}

			store.save()?;

			self.stores.insert(canonical_id.clone(), store);
			Ok(self.stores.get_mut(&canonical_id).unwrap())
		}
	}

	/// Read a profile without activating it.
	///
	/// Unlike `get_profile_store_mut`, this never creates, modifies or saves the profile. In particular, it does not
	/// discard instances of missing plugins, so it is safe to use on profiles that the user has not opened.
	pub fn read_profile(&self, device: &DeviceInfo, id: &str) -> Result<Profile, anyhow::Error> {
		let canonical_id = Self::canonical_id(&device.id, id);
		if let Some(store) = self.stores.get(&canonical_id) {
			return Ok(store.value.clone());
		}
		if !get_device_profiles(&device.id)?.iter().any(|v| v == id) {
			return Err(anyhow!("profile not found"));
		}

		let default = Profile {
			id: id.to_owned(),
			keys: Vec::new(),
			sliders: Vec::new(),
			infobars: Vec::new(),

			stale: false,
		};
		let mut profile = Store::new_concurrent(&canonical_id, &config_dir().join("profiles"), default).value;
		profile.keys.resize((device.rows * device.columns + device.touchpoints) as usize, None);
		profile.sliders.resize(device.encoders as usize, None);
		profile.infobars.resize(device.infobars as usize, None);
		Ok(profile)
	}

	pub fn remove_profile(&mut self, device: &str, id: &str) {
		self.stores.remove(&Self::canonical_id(device, id));
		crate::events::frontend::instances::forget_images(device, id);
	}

	pub fn delete_profile(&mut self, device: &str, id: &str) {
		self.remove_profile(device, id);
		let config_dir = config_dir();
		let id = native_path(id);
		let path = config_dir.join("profiles").join(device).join(format!("{id}.json"));
		let _ = fs::remove_file(&path);
		// This is safe as `remove_dir` errors if the directory is not empty.
		let _ = fs::remove_dir(path.parent().unwrap());
		let images_path = config_dir.join("images").join(device).join(id);
		let _ = fs::remove_dir_all(images_path);
	}

	/// Copies the files of a profile. It has to be saved first.
	pub async fn copy_profile(&mut self, device: &DeviceInfo, id: &str, new_id: &str) -> Result<(), anyhow::Error> {
		let (path, new_path) = (native_path(id), native_path(new_id));
		let profiles = config_dir().join("profiles").join(&device.id);
		let new_file = profiles.join(format!("{new_path}.json"));
		if let Some(parent) = new_file.parent() {
			fs::create_dir_all(parent)?;
		}
		fs::copy(profiles.join(format!("{path}.json")), new_file)?;

		let images = config_dir().join("images").join(&device.id);
		if images.join(&path).exists() {
			copy_dir(images.join(&path), images.join(&new_path))?;
		}

		self.get_profile_store_mut(device, new_id).await?;
		Ok(())
	}

	/// Changes actions that open profiles of a device, and saves the profiles that they are on. Returns the instances that were changed.
	///
	/// The callback gets the ID of the profile that an instance is on, which is empty on other devices, and returns whether it has changed the instance.
	pub fn change_links(&mut self, device: &str, mut change: impl FnMut(&str, &mut ActionInstance) -> bool) -> Vec<ActionInstance> {
		let mut changed = vec![];
		for store in self.stores.values_mut() {
			let before = changed.len();
			let value = &mut store.value;
			for parent in value.keys.iter_mut().chain(&mut value.sliders).chain(&mut value.infobars).flatten() {
				let ActionInstance { context, children, .. } = parent;
				let from = if context.device == device && !is_hidden_profile(&context.profile) {
					context.profile.clone()
				} else {
					String::new()
				};
				let is_here = context.device == device;
				let children = children.take();
				// The built-in action can also open a profile of another device.
				let mut visit = |instance: &mut ActionInstance| {
					let other = instance.settings.get("device").and_then(|other| other.as_str()).filter(|other| !other.is_empty());
					if other.map_or(is_here, |other| other == device) && change(&from, instance) {
						changed.push(instance.clone());
					}
				};
				visit(parent);
				parent.children = children.map(|mut children| {
					children.iter_mut().for_each(&mut visit);
					children
				});
			}
			if changed.len() > before
				&& let Err(error) = save_store(store)
			{
				log::error!("Failed to save a profile: {error}");
			}
		}
		changed
	}

	pub fn all_from_plugin(&self, plugin: &str) -> Vec<crate::shared::ActionContext> {
		let mut all = vec![];
		for store in self.stores.values() {
			for instance in store.value.keys.iter().chain(&store.value.sliders).chain(&store.value.infobars).flatten() {
				if instance.action.plugin == plugin {
					all.push(instance.context.clone());
				} else if let Some(children) = &instance.children {
					for child in children {
						if child.action.plugin == plugin {
							all.push(child.context.clone());
						}
					}
				}
			}
		}
		all
	}
}

#[derive(Serialize, Deserialize)]
pub struct DeviceConfig {
	pub selected_profile: String,
	#[serde(flatten)]
	pub profiles: SavedProfiles,
}

impl super::NotProfile for DeviceConfig {}

pub struct DeviceStores {
	stores: HashMap<String, Store<DeviceConfig>>,
}

impl DeviceStores {
	fn get_store(&mut self, device: &str) -> Result<&mut Store<DeviceConfig>, anyhow::Error> {
		if !self.stores.contains_key(device) {
			let default = DeviceConfig {
				selected_profile: "Default".to_owned(),
				profiles: SavedProfiles::default(),
			};

			let store = Store::new(device, &config_dir().join("profiles"), default).context(format!("Failed to create store for device config {}", device))?;
			store.save()?;

			self.stores.insert(device.to_owned(), store);
		}
		Ok(self.stores.get_mut(device).unwrap())
	}

	pub fn get_selected_profile(&mut self, device: &str) -> Result<String, anyhow::Error> {
		let selected = self.get_store(device)?.value.selected_profile.clone();
		if profile_exists(device, &selected) {
			return Ok(selected);
		}
		let all = get_device_profiles(device)?;
		Ok(all.into_iter().find(|id| !is_hidden_profile(id)).unwrap_or(selected))
	}

	pub fn set_selected_profile(&mut self, device: &str, id: String) -> Result<(), anyhow::Error> {
		let store = self.get_store(device)?;
		store.value.selected_profile = id;
		store.save()
	}

	/// The profiles of a device as the user sees them.
	pub fn get_profiles(&mut self, device: &str) -> Result<Profiles, anyhow::Error> {
		let ids: Vec<String> = get_device_profiles(device)?.into_iter().filter(|id| !is_hidden_profile(id)).collect();
		let store = self.get_store(device)?;
		if store.value.profiles.page_sets.is_none() {
			store.value.profiles.page_sets = Some(pages::from_names(ids.clone()));
			store.save()?;
		}
		Ok(Profiles::read(&ids, &store.value.profiles))
	}

	pub fn set_profiles(&mut self, device: &str, profiles: &Profiles) -> Result<(), anyhow::Error> {
		let store = self.get_store(device)?;
		store.value.profiles = profiles.write();
		store.save()
	}
}

/// A profile is saved in the first of these. The others belong to a save that is not finished.
const PROFILE_EXTENSIONS: [&str; 3] = [".json", ".json.bak", ".json.temp"];

/// Whether a profile is used internally, such as for drafts. Users cannot choose names that start like this.
pub fn is_hidden_profile(id: &str) -> bool {
	id.starts_with('~')
}

/// Whether a profile has been saved. Its usual file is missing for a moment while it is replaced.
fn profile_exists(device: &str, id: &str) -> bool {
	let directory = config_dir().join("profiles").join(device);
	PROFILE_EXTENSIONS.iter().any(|extension| directory.join(format!("{}{extension}", native_path(id))).is_file())
}

/// Get the IDs of all profiles of a device, including hidden ones.
pub fn get_device_profiles(device: &str) -> Result<Vec<String>, anyhow::Error> {
	let mut profiles: Vec<String> = vec![];

	let device_path = config_dir().join("profiles").join(device);
	fs::create_dir_all(&device_path)?;
	let entries = fs::read_dir(device_path)?;

	let id_of = |entry: &fs::DirEntry| {
		let name = entry.file_name().to_string_lossy().into_owned();
		PROFILE_EXTENSIONS.iter().find_map(|extension| name.strip_suffix(extension)).map(str::to_owned)
	};

	for entry in entries.flatten() {
		if entry.path().is_file() {
			profiles.extend(id_of(&entry));
		} else if entry.path().is_dir() {
			let folder = entry.file_name().to_string_lossy().into_owned();
			let files = fs::read_dir(entry.path())?.flatten().filter(|file| file.path().is_file());
			profiles.extend(files.filter_map(|file| id_of(&file)).map(|name| format!("{folder}/{name}")));
		}
	}
	// A profile that is just being saved has several files.
	profiles.sort();
	profiles.dedup();

	if profiles.iter().all(|id| is_hidden_profile(id)) {
		profiles.push("Default".to_owned());
	}

	Ok(profiles)
}

/// A singleton object to contain all active Store instances that hold a profile.
pub static PROFILE_STORES: LazyLock<RwLock<ProfileStores>> = LazyLock::new(|| RwLock::new(ProfileStores { stores: HashMap::new() }));

/// A singleton object to manage Store instances for device configurations.
pub static DEVICE_STORES: LazyLock<RwLock<DeviceStores>> = LazyLock::new(|| RwLock::new(DeviceStores { stores: HashMap::new() }));

pub struct Locks<'a> {
	#[allow(dead_code)]
	pub device_stores: RwLockReadGuard<'a, DeviceStores>,
	pub profile_stores: RwLockReadGuard<'a, ProfileStores>,
}

pub async fn acquire_locks() -> Locks<'static> {
	let device_stores = DEVICE_STORES.read().await;
	let profile_stores = PROFILE_STORES.read().await;
	Locks { device_stores, profile_stores }
}

pub struct LocksMut<'a> {
	pub device_stores: RwLockWriteGuard<'a, DeviceStores>,
	pub profile_stores: RwLockWriteGuard<'a, ProfileStores>,
}

pub async fn acquire_locks_mut() -> LocksMut<'static> {
	let device_stores = DEVICE_STORES.write().await;
	let profile_stores = PROFILE_STORES.write().await;
	LocksMut { device_stores, profile_stores }
}

pub async fn get_slot<'a>(context: &crate::shared::Context, locks: &'a Locks<'_>) -> Result<&'a Option<crate::shared::ActionInstance>, anyhow::Error> {
	let device = DEVICES.get(&context.device).ok_or_else(|| anyhow!("device not found"))?;
	let store = locks.profile_stores.get_profile_store(&device, &context.profile)?;

	let configured = match &context.controller[..] {
		"Encoder" => store.value.sliders.get(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
		"Infobar" => store.value.infobars.get(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
		_ => store.value.keys.get(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
	};

	Ok(configured)
}

pub async fn get_slot_mut<'a>(context: &crate::shared::Context, locks: &'a mut LocksMut<'_>) -> Result<&'a mut Option<crate::shared::ActionInstance>, anyhow::Error> {
	let store = locks.profile_stores.get_existing_store_mut(&context.device, &context.profile).await?;

	let configured = match &context.controller[..] {
		"Encoder" => store.value.sliders.get_mut(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
		"Infobar" => store.value.infobars.get_mut(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
		_ => store.value.keys.get_mut(context.position as usize).ok_or_else(|| anyhow!("index out of bounds"))?,
	};

	Ok(configured)
}

pub async fn get_instance<'a>(context: &crate::shared::ActionContext, locks: &'a Locks<'_>) -> Result<Option<&'a crate::shared::ActionInstance>, anyhow::Error> {
	let slot = get_slot(&(context.into()), locks).await?;
	if let Some(instance) = slot {
		if instance.context == *context {
			return Ok(Some(instance));
		} else if let Some(children) = &instance.children {
			for child in children {
				if child.context == *context {
					return Ok(Some(child));
				}
			}
		}
	}
	Ok(None)
}

pub async fn get_instance_mut<'a>(context: &crate::shared::ActionContext, locks: &'a mut LocksMut<'_>) -> Result<Option<&'a mut crate::shared::ActionInstance>, anyhow::Error> {
	let slot = get_slot_mut(&(context.into()), locks).await?;
	if let Some(instance) = slot {
		if instance.context == *context {
			return Ok(Some(instance));
		} else if let Some(children) = &mut instance.children {
			for child in children {
				if child.context == *context {
					return Ok(Some(child));
				}
			}
		}
	}
	Ok(None)
}

/// Remember that a profile has changes that are not saved yet. They are saved every few seconds.
pub fn mark_profile_stale(device: &str, id: &str, locks: &mut LocksMut<'_>) {
	if let Some(store) = locks.profile_stores.stores.get_mut(&ProfileStores::canonical_id(device, id)) {
		store.value.stale = true;
	}
}

fn save_store(store: &mut Store<Profile>) -> Result<(), anyhow::Error> {
	// Pictures are only written the first time, as the profile refers to their files from then on.
	crate::pictures::store_all(&mut store.value);
	store.save()?;
	store.value.stale = false;
	Ok(())
}

pub async fn save_profile(device_id: &str, id: &str, locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	save_store(locks.profile_stores.get_existing_store_mut(device_id, id).await?)
}

/// Saves the profiles of a device, or of all devices, that have changes.
pub fn save_stale_profiles(device: Option<&str>, locks: &mut LocksMut<'_>) {
	for (id, store) in &mut locks.profile_stores.stores {
		if store.value.stale
			&& device.is_none_or(|device| Path::new(id).starts_with(device))
			&& let Err(error) = save_store(store)
		{
			log::error!("Failed to save profile {id}: {error}");
		}
	}
}

pub async fn flush_stale_profiles() {
	save_stale_profiles(None, &mut acquire_locks_mut().await);
}
