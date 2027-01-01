use super::Error;

use crate::assistant::drafts::put_instance;
use crate::shared::{ActionContext, ActionInstance, CATEGORIES, Context, DEVICES, DeviceInfo};
use crate::store::pages::{self, Page, PagedProfile, Profiles};
use crate::store::profiles::{LocksMut, acquire_locks, acquire_locks_mut, get_device_profiles, get_slot_mut, save_profile, save_stale_profiles};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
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

	save_stale_profiles(Some(&device), &mut locks);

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
	SetColour {
		id: String,
		colour: String,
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
	/// Sorts profiles by their first pages.
	SortProfiles {
		profiles: Vec<String>,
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
	let Applied { profiles: after, created, deleted } = apply(&info, &change, &before, &mut locks).await?;
	locks.device_stores.set_profiles(&device, &after)?;
	if matches!(change, ProfileChange::AddPage { .. } | ProfileChange::Connect { .. }) {
		add_page_buttons(&info, &before, &after, &mut locks).await?;
	}
	replace_page_links(&info, &before, &after, &mut locks).await?;
	let replaced = before.replaced_first_pages(&after);
	for instance in follow_first_pages(&device, &before, &after, &replaced, &mut locks) {
		let _ = crate::events::outbound::settings::did_receive_settings(&instance, false).await;
	}
	// Keys must not lead to files that are gone, even if the app is closed in between.
	for id in &deleted {
		crate::animations::close_files(&crate::shared::config_dir().join("images").join(&device).join(id)).await;
		locks.profile_stores.delete_profile(&device, id);
	}
	// The application watcher locks its profiles first, so this must not wait for them while the others are locked.
	drop(locks);
	update_application_profiles(&device, &replaced, &deleted).await?;

	rerender_images(&app).await?;
	Ok(ChangedProfiles {
		profiles: after.0,
		created: created.into_iter().next(),
	})
}

/// What a change does to the profiles of a device. Files that are not needed any more are still there.
struct Applied {
	profiles: Profiles,
	created: Vec<String>,
	deleted: Vec<String>,
}

/// Works out the profiles after a change, and creates the files of new ones. Nothing is changed if this fails.
async fn apply(device: &DeviceInfo, change: &ProfileChange, before: &Profiles, locks: &mut LocksMut<'_>) -> Result<Applied, anyhow::Error> {
	let mut profiles = before.clone();
	let mut created = vec![];
	let mut deleted = vec![];
	let original = |id: &str| before.containing(id).ok_or_else(|| anyhow::anyhow!("profile {id} not found"));

	match change {
		ProfileChange::Create { name } => {
			let id = pages::new_id(name, &get_device_profiles(&device.id)?);
			profiles.add(name, vec![Page::new(&id)])?;
			locks.profile_stores.get_profile_store_mut(device, &id).await?;
			created.push(id);
		}
		ProfileChange::Duplicate { id, name } => {
			let profile = original(id)?;
			let copies = copy_pages(device, &profile.pages, name, locks).await?;
			created.extend(copies.iter().map(|page| page.id.clone()));
			profiles.add_copy(id, name, copies)?;
		}
		ProfileChange::AddPage { id } => {
			let profile = original(id)?;
			let new_id = pages::new_id(&format!("{} {}", profile.full_name(), profile.pages.len() + 1), &get_device_profiles(&device.id)?);
			profiles.add_page(id, &new_id)?;
			locks.profile_stores.get_profile_store_mut(device, &new_id).await?;
			created.push(new_id);
		}
		ProfileChange::Delete { pages } => {
			for id in pages {
				profiles.remove(id);
			}
			if profiles.0.is_empty() || pages.contains(&locks.device_stores.get_selected_profile(&device.id)?) {
				anyhow::bail!("the profile that is open can not be deleted");
			}
			deleted = pages.clone();
		}
		ProfileChange::Rename { id, name } => profiles.rename(id, name)?,
		ProfileChange::SetColour { id, colour } => profiles.set_colour(id, colour)?,
		ProfileChange::NamePage { id, title } => profiles.set_title(id, title)?,
		ProfileChange::SortPages { pages } => profiles.sort_pages(pages)?,
		ProfileChange::SortProfiles { profiles: order } => profiles.sort(order),
		ProfileChange::Connect { id, other } => profiles.connect(id, other)?,
		ProfileChange::Disconnect { id } => profiles.disconnect(id)?,
	}
	Ok(Applied { profiles, created, deleted })
}

/// Copies pages with their files. The copies open each other, and not the originals.
async fn copy_pages(device: &DeviceInfo, originals: &[Page], name: &str, locks: &mut LocksMut<'_>) -> Result<Vec<Page>, anyhow::Error> {
	let mut copies: Vec<Page> = vec![];
	for page in originals {
		let id = pages::new_id(name, &get_device_profiles(&device.id)?);
		// The files are copied, so they have to be up to date.
		save_profile(&device.id, &page.id, locks).await?;
		locks.profile_stores.copy_profile(device, &page.id, &id).await?;
		copies.push(Page { id, title: page.title.clone() });
	}
	let copy_of = |target: &str| originals.iter().position(|page| page.id == target).map(|index| copies[index].id.clone());
	locks
		.profile_stores
		.change_links(&device.id, |from, instance| copies.iter().any(|page| page.id == from) && change_targets(instance, copy_of));
	Ok(copies)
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

/// Whatever opens a profile opens its first page, so it is changed if another page takes that place. Returns the instances that were changed.
fn follow_first_pages(device: &str, before: &Profiles, after: &Profiles, replaced: &[(String, String)], locks: &mut LocksMut<'_>) -> Vec<ActionInstance> {
	if replaced.is_empty() {
		return vec![];
	}
	locks.profile_stores.change_links(device, |from, instance| {
		change_targets(instance, |target| {
			let (_, new) = replaced.iter().find(|(old, _)| old == target)?;
			// Other pages of the same profile mean this page, unless it is gone.
			let is_own_page = before.containing(target).is_some_and(|profile| profile.contains(from));
			(!is_own_page || after.containing(target).is_none()).then(|| new.clone())
		})
	})
}

async fn update_application_profiles(device: &str, replaced: &[(String, String)], deleted: &[String]) -> Result<(), anyhow::Error> {
	let mut applications = crate::application_watcher::APPLICATION_PROFILES.write().await;
	for devices in applications.value.values_mut() {
		if let Some(profile) = devices.get_mut(device) {
			if let Some((_, new)) = replaced.iter().find(|(old, _)| old == profile) {
				*profile = new.clone();
			} else if deleted.contains(profile) {
				devices.remove(device);
			}
		}
	}
	applications.value.retain(|_, devices| !devices.is_empty());
	applications.save()
}

const SWITCH_PROFILE: &str = "com.amansprojects.starterpack.switchprofile";
const PREVIOUS_PAGE: &str = "com.amansprojects.starterpack.previouspage";
const NEXT_PAGE: &str = "com.amansprojects.starterpack.nextpage";

/// The first and the last touch point of a device, with the action that they have on pages and how many pages it goes further.
fn page_buttons(device: &DeviceInfo) -> Vec<(u8, &'static str, i32)> {
	if device.touchpoints < 2 {
		return vec![];
	}
	let first = device.rows * device.columns;
	vec![(first, PREVIOUS_PAGE, -1), (first + device.touchpoints - 1, NEXT_PAGE, 1)]
}

fn touch_point(device: &DeviceInfo, profile: &str, position: u8) -> Context {
	Context {
		device: device.id.clone(),
		profile: profile.to_owned(),
		controller: "Keypad".to_owned(),
		position,
	}
}

/// Lets pages that were just connected be opened on the device right away, if their touch points are not used for something else.
async fn add_page_buttons(device: &DeviceInfo, before: &Profiles, after: &Profiles, locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	for profile in after.0.iter().filter(|profile| profile.pages.len() > 1) {
		for page in &profile.pages {
			if before.containing(&page.id).is_some_and(|profile| profile.pages.len() > 1) {
				// If its touch points are empty, the user has cleared them.
				continue;
			}
			for (position, action, _) in page_buttons(device) {
				let context = touch_point(device, &page.id, position);
				if get_slot_mut(&context, locks).await?.is_some() {
					continue;
				}
				// They do the same as on the other pages, also when they are held.
				let mut settings = json!({});
				for other in profile.pages.iter().filter(|other| other.id != page.id) {
					if let Some(instance) = get_slot_mut(&touch_point(device, &other.id, position), locks).await?
						&& instance.action.uuid == action
					{
						settings = instance.settings.clone();
						break;
					}
				}
				put_action(&context, action, settings, locks).await?;
			}
		}
	}
	Ok(())
}

/// Replaces touch points that open the page before or after their own with the actions for that, as they would open the wrong one
/// once the pages are in another order. What they open when held stays. Those with a picture or title are for one certain page.
async fn replace_page_links(device: &DeviceInfo, before: &Profiles, after: &Profiles, locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	for profile in before.0.iter().filter(|profile| profile.pages.len() > 1) {
		for page in &profile.pages {
			if after.containing(&page.id).is_none_or(|new| new.pages.len() < 2 || new.pages == profile.pages) {
				continue;
			}
			for (position, action, offset) in page_buttons(device) {
				let context = touch_point(device, &page.id, position);
				let Some(instance) = get_slot_mut(&context, locks).await? else { continue };
				if plain_link(instance).is_some_and(|target| before.neighbour(&page.id, offset) == Some(target)) {
					let hold = instance.settings.get("hold").filter(|hold| !hold.is_null());
					let settings = hold.map_or_else(|| json!({}), |hold| json!({ "hold": hold }));
					put_action(&context, action, settings, locks).await?;
				}
			}
		}
	}
	Ok(())
}

/// The profile that a key opens when tapped, if the user has not changed how it looks. It can open another one when held.
fn plain_link(instance: &ActionInstance) -> Option<&str> {
	let has_look = instance
		.states
		.iter()
		.any(|state| state.image_override.is_some() || state.text_override.as_ref().is_some_and(|text| !text.is_empty()));
	let has_more = instance.settings.as_object()?.iter().any(|(key, value)| key != "profile" && key != "hold" && !value.is_null());
	if instance.action.uuid != SWITCH_PROFILE || has_look || has_more {
		return None;
	}
	instance.settings.get("profile")?.as_str()
}

/// Puts an action in a slot, if it is installed.
async fn put_action(context: &Context, uuid: &str, settings: Value, locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	let action = {
		let categories = CATEGORIES.read().await;
		categories.values().flat_map(|category| &category.actions).find(|action| action.uuid == uuid).cloned()
	};
	let Some(action) = action else { return Ok(()) };
	let instance = ActionInstance {
		states: action.states.clone(),
		action,
		context: ActionContext::from_context(context.clone(), 0),
		current_state: 0,
		settings,
		children: None,
	};
	put_instance(context, Some(instance), locks).await
}

pub async fn rerender_images(app: &AppHandle) -> Result<(), anyhow::Error> {
	let window = app.get_webview_window("main").unwrap();
	window.emit("rerender_images", ())?;
	Ok(())
}
