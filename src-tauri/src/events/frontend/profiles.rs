use super::Error;

use crate::assistant::drafts::put_instance;
use crate::shared::{ActionContext, ActionInstance, CATEGORIES, Context, DEVICES, DeviceInfo};
use crate::store::pages::{self, Page, PagedProfile, Profiles};
use crate::store::profiles::{LocksMut, acquire_locks, acquire_locks_mut, get_device_profiles, get_slot_mut, save_profile, save_profile_now};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, command};

#[command]
pub async fn get_profiles(device: String) -> Result<Vec<PagedProfile>, Error> {
	Ok(acquire_locks_mut().await.device_stores.get_profiles(&device)?.0)
}

#[command]
pub async fn get_profile(device: String, id: String) -> Result<crate::shared::Profile, Error> {
	let locks = acquire_locks().await;
	let Some(device) = DEVICES.get(&device) else {
		return Err(Error::new(format!("device {device} not found")));
	};

	Ok(locks.profile_stores.read_profile(&device, &id)?)
}

#[command]
pub async fn get_selected_profile(device: String) -> Result<crate::shared::Profile, Error> {
	let mut locks = acquire_locks_mut().await;
	if !DEVICES.contains_key(&device) {
		return Err(Error::new(format!("device {device} not found")));
	}

	let selected_profile = locks.device_stores.get_selected_profile(&device)?;
	let profile = locks.profile_stores.get_profile_store(&DEVICES.get(&device).unwrap(), &selected_profile)?;

	Ok(profile.value.clone())
}

#[allow(clippy::flat_map_identity)]
#[command]
pub async fn set_selected_profile(device: String, id: String) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	if !DEVICES.contains_key(&device) {
		return Err(Error::new(format!("device {device} not found")));
	}

	// Only the user creates profiles, so that a link to a profile that was deleted does not bring back an empty one.
	if !get_device_profiles(&device)?.contains(&id) {
		return Err(Error::new(format!("profile {id} not found")));
	}

	// If a profile save is pending for this device, save it immediately to prevent losing profile data
	if let Err(error) = save_profile_now(&device, &mut locks).await {
		log::error!("Failed to save profile for device {device}: {error}");
	}

	let selected_profile = locks.device_stores.get_selected_profile(&device)?;

	if selected_profile != id {
		let old_profile = &locks.profile_stores.get_profile_store(&DEVICES.get(&device).unwrap(), &selected_profile)?.value;
		for instance in old_profile
			.keys
			.iter()
			.flatten()
			.chain(&mut old_profile.sliders.iter().flatten())
			.chain(&mut old_profile.infobars.iter().flatten())
		{
			if !matches!(instance.action.uuid.as_str(), "opendeck.multiaction" | "opendeck.toggleaction") {
				let _ = crate::events::outbound::will_appear::will_disappear(instance, false).await;
			} else {
				for child in instance.children.as_ref().unwrap() {
					let _ = crate::events::outbound::will_appear::will_disappear(child, false).await;
				}
			}
		}
	}

	// The store does not exist yet if the profile was added while the device is connected.
	let store = locks.profile_stores.get_profile_store_mut(&DEVICES.get(&device).unwrap(), &id).await?;
	let new_profile = &store.value;
	for instance in new_profile
		.keys
		.iter()
		.flatten()
		.chain(&mut new_profile.sliders.iter().flatten())
		.chain(&mut new_profile.infobars.iter().flatten())
	{
		if !matches!(instance.action.uuid.as_str(), "opendeck.multiaction" | "opendeck.toggleaction") {
			let _ = crate::events::outbound::will_appear::will_appear(instance).await;
		} else {
			for child in instance.children.as_ref().unwrap() {
				let _ = crate::events::outbound::will_appear::will_appear(child).await;
			}
		}
	}
	store.save()?;
	let new_profile = store.value.clone();

	locks.device_stores.set_selected_profile(&device, id.clone())?;
	drop(locks);

	if selected_profile != id {
		super::instances::show_latest_images(&new_profile, &device).await;
	}

	Ok(())
}

/// Send the images of the profile that is open on a device to it once more.
pub async fn show_selected_profile(device: &str) -> Result<(), anyhow::Error> {
	let mut locks = acquire_locks_mut().await;
	let selected = locks.device_stores.get_selected_profile(device)?;
	let info = DEVICES.get(device).map(|info| info.clone()).ok_or_else(|| anyhow::anyhow!("device {device} not found"))?;
	let profile = locks.profile_stores.get_profile_store(&info, &selected)?.value.clone();
	drop(locks);
	super::instances::show_latest_images(&profile, device).await;
	Ok(())
}

/// Something that the user does with the profiles of a device. Profiles are given by the ID of any of their pages.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProfileChange {
	Create {
		name: String,
	},
	Duplicate {
		id: String,
		name: String,
	},
	Rename {
		id: String,
		name: String,
	},
	/// Deletes single pages.
	Delete {
		pages: Vec<String>,
	},
	AddPage {
		id: String,
	},
	NamePage {
		id: String,
		title: String,
	},
	SortPages {
		pages: Vec<String>,
	},
	/// Adds the pages of another profile behind the own ones.
	Connect {
		id: String,
		other: String,
	},
	/// Makes a page a profile of its own.
	Disconnect {
		id: String,
	},
}

#[derive(Serialize)]
pub struct ChangedProfiles {
	profiles: Vec<PagedProfile>,
	/// The first page that was added.
	created: Option<String>,
}

#[command]
pub async fn change_profiles(app: AppHandle, device: String, change: ProfileChange) -> Result<ChangedProfiles, Error> {
	let Some(info) = DEVICES.get(&device).map(|info| info.clone()) else {
		return Err(Error::new(format!("device {device} not found")));
	};
	let mut locks = acquire_locks_mut().await;
	let before = locks.device_stores.get_profiles(&device)?;
	let mut after = before.clone();
	let mut created = vec![];
	let mut deleted = vec![];
	let new_page = |id: &str| Page {
		id: id.to_owned(),
		title: String::new(),
	};

	// Nothing is changed if one of these fails.
	match &change {
		ProfileChange::Create { name } => {
			let id = pages::new_id(name, &get_device_profiles(&device)?);
			after.add(name, vec![new_page(&id)])?;
			locks.profile_stores.get_profile_store_mut(&info, &id).await?;
			created.push(id);
		}
		ProfileChange::Duplicate { id, name } => {
			let Some(original) = before.containing(id) else {
				return Err(Error::new(format!("profile {id} not found")));
			};
			let mut copies = vec![];
			for page in &original.pages {
				let mut taken = get_device_profiles(&device)?;
				taken.extend(created.clone());
				let copy = pages::new_id(name, &taken);
				// The files are copied, so they have to be up to date.
				save_profile(&device, &page.id, &mut locks).await?;
				locks.profile_stores.copy_profile(&info, &page.id, &copy).await?;
				copies.push(Page {
					id: copy.clone(),
					title: page.title.clone(),
				});
				created.push(copy);
			}
			after.add_copy(name, copies)?;
			// Pages of the copy open each other, and not those of the original.
			let copy_of = |target: &str| original.pages.iter().position(|page| page.id == target).map(|index| created[index].clone());
			locks
				.profile_stores
				.change_links(&device, |from, instance| created.iter().any(|id| id == from) && change_targets(instance, copy_of));
		}
		ProfileChange::Rename { id, name } => after.rename(id, name)?,
		ProfileChange::Delete { pages } => {
			for id in pages {
				after.remove(id);
			}
			if after.0.is_empty() || pages.contains(&locks.device_stores.get_selected_profile(&device)?) {
				return Err(Error::new("the profile that is open can not be deleted".to_owned()));
			}
			deleted = pages.clone();
		}
		ProfileChange::AddPage { id } => {
			let Some(profile) = before.containing(id) else {
				return Err(Error::new(format!("profile {id} not found")));
			};
			let new_id = pages::new_id(&format!("{} {}", profile.full_name(), profile.pages.len() + 1), &get_device_profiles(&device)?);
			after.add_page(id, &new_id)?;
			locks.profile_stores.get_profile_store_mut(&info, &new_id).await?;
			created.push(new_id);
		}
		ProfileChange::NamePage { id, title } => after.set_title(id, title)?,
		ProfileChange::SortPages { pages } => after.sort(pages)?,
		ProfileChange::Connect { id, other } => after.connect(id, other)?,
		ProfileChange::Disconnect { id } => after.disconnect(id)?,
	}

	locks.device_stores.set_profiles(&device, &after)?;
	for id in &deleted {
		crate::animations::close_files(&crate::shared::config_dir().join("images").join(&device).join(id)).await;
		locks.profile_stores.delete_profile(&device, id);
	}
	let replaced = before.replaced_first_pages(&after);
	for instance in update_links(&device, &before, &after, &replaced, &mut locks) {
		let _ = crate::events::outbound::settings::did_receive_settings(&instance, false).await;
	}

	if matches!(change, ProfileChange::AddPage { .. } | ProfileChange::Connect { .. }) {
		// Pages can be opened on the device right away. If its touch points were cleared later, they stay like that.
		let added = after.0.iter().filter(|profile| profile.pages.len() > 1).flat_map(|profile| {
			let old = before.containing(profile.first()).filter(|old| old.pages.len() > 1);
			profile.pages.iter().filter(move |page| old.is_none_or(|old| !old.contains(&page.id)))
		});
		let added = added.map(|page| page.id.clone()).collect::<Vec<_>>();
		add_page_buttons(&info, &added, &mut locks).await?;
	}
	drop(locks);

	// This must not wait for the others while it is locked, as the application watcher locks it first.
	let mut applications = crate::application_watcher::APPLICATION_PROFILES.write().await;
	for devices in applications.value.values_mut() {
		if let Some(profile) = devices.get_mut(&device) {
			if let Some((_, new)) = replaced.iter().find(|(old, _)| old == profile) {
				*profile = new.clone();
			} else if deleted.contains(profile) {
				devices.remove(&device);
			}
		}
	}
	applications.value.retain(|_, devices| !devices.is_empty());
	applications.save()?;
	drop(applications);

	rerender_images(&app).await?;
	Ok(ChangedProfiles {
		profiles: after.0,
		created: created.into_iter().next(),
	})
}

/// Settings that hold a profile to open, in the built-in action and in plugins with similar ones.
const LINK_SETTINGS: [&str; 6] = ["profile", "tap", "hold", "anticlockwise", "clockwise", "page"];

/// Changes the profiles that an instance opens. Returns whether there was something to change.
fn change_targets(instance: &mut ActionInstance, new_target: impl Fn(&str) -> Option<String>) -> bool {
	let mut is_changed = false;
	for key in LINK_SETTINGS {
		if let Some(value) = instance.settings.get_mut(key)
			&& let Some(new) = value.as_str().and_then(&new_target)
		{
			*value = new.into();
			is_changed = true;
		}
	}
	is_changed
}

/// The page that an instance opens, if it does not say in any way which one that is.
fn page_key_target(instance: &ActionInstance) -> Option<&str> {
	let state = instance.states.get(instance.current_state as usize)?;
	let is_plain = state.image_override.is_none() && state.text_override.as_deref().unwrap_or_default().chars().all(|c| c.is_ascii_digit() || c.is_whitespace());
	let is_single = LINK_SETTINGS.iter().filter(|key| instance.settings.get(key).is_some_and(|value| !value.is_null())).count() == 1;
	if is_plain && is_single && instance.children.is_none() {
		instance.settings.get("profile")?.as_str()
	} else {
		None
	}
}

/// Keeps what keys are for after pages were sorted or removed.
fn update_links(device: &str, before: &Profiles, after: &Profiles, replaced: &[(String, String)], locks: &mut LocksMut<'_>) -> Vec<ActionInstance> {
	let mut changed = vec![];
	// Keys without a picture or title are for the previous or next page, or for all pages in a row.
	for old in &before.0 {
		let ids = |profile: &PagedProfile| profile.pages.iter().map(|page| page.id.clone()).collect::<Vec<_>>();
		// Profiles are recognised by their names, and otherwise by their pages.
		let Some(new) = after.named(&old.folder, &old.name).or_else(|| after.containing(old.first())) else {
			continue;
		};
		let (old_order, new_order) = (ids(old), ids(new));
		if old_order.len() < 2 || old_order == new_order {
			continue;
		}
		let target_on = |from: &str, instance: &ActionInstance| page_key_target(instance).filter(|target| old.contains(from) && old.contains(target)).map(str::to_owned);

		let mut keys: pages::PageKeys = vec![];
		locks.profile_stores.change_links(device, |from, instance| {
			if let Some(target) = target_on(from, instance) {
				match keys.iter_mut().find(|(page, _)| page == from) {
					Some((_, targets)) => targets.push(target),
					None => keys.push((from.to_owned(), vec![target])),
				}
			}
			false
		});
		let mut keys = pages::updated_page_keys(&keys, &old_order, &new_order);
		changed.extend(locks.profile_stores.change_links(device, |from, instance| {
			let Some(target) = target_on(from, instance) else { return false };
			let Some((_, targets)) = keys.iter_mut().find(|(page, _)| page == from) else { return false };
			let new = targets.remove(0);
			let is_changed = new != target;
			instance.settings["profile"] = new.into();
			is_changed
		}));
	}

	// Whatever opens a profile opens its first page.
	if !replaced.is_empty() {
		changed.extend(locks.profile_stores.change_links(device, |from, instance| {
			change_targets(instance, |target| {
				let (_, new) = replaced.iter().find(|(old, _)| old == target)?;
				let is_own_page = before.containing(target).is_some_and(|profile| profile.contains(from));
				(!is_own_page || after.containing(target).is_none()).then(|| new.clone())
			})
		}));
	}

	changed
}

/// Puts actions that open the previous and the next page on the first and last touch point of profiles, unless they are used already.
async fn add_page_buttons(info: &DeviceInfo, profiles: &[String], locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	if info.touchpoints < 2 {
		return Ok(());
	}
	let first = info.rows * info.columns;
	let buttons = [
		(first, "com.amansprojects.starterpack.previouspage"),
		(first + info.touchpoints - 1, "com.amansprojects.starterpack.nextpage"),
	];

	for profile in profiles {
		for (position, uuid) in buttons {
			let context = Context {
				device: info.id.clone(),
				profile: profile.clone(),
				controller: "Keypad".to_owned(),
				position,
			};
			if get_slot_mut(&context, locks).await?.is_some() {
				continue;
			}
			let categories = CATEGORIES.read().await;
			let Some(action) = categories.values().flat_map(|category| &category.actions).find(|action| action.uuid == uuid).cloned() else {
				continue;
			};
			drop(categories);
			let instance = ActionInstance {
				states: action.states.clone(),
				action,
				context: ActionContext::from_context(context.clone(), 0),
				current_state: 0,
				settings: serde_json::Value::Object(serde_json::Map::new()),
				children: None,
			};
			put_instance(&context, Some(instance), locks).await?;
		}
	}
	Ok(())
}

pub async fn rerender_images(app: &AppHandle) -> Result<(), anyhow::Error> {
	let window = app.get_webview_window("main").unwrap();
	window.emit("rerender_images", ())?;
	Ok(())
}
