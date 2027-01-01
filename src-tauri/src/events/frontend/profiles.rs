use super::Error;

use crate::assistant::drafts::put_instance;
use crate::shared::{ActionContext, ActionInstance, CATEGORIES, Context, DEVICES};
use crate::store::pages::PageSet;
use crate::store::profiles::{acquire_locks, acquire_locks_mut, get_device_profiles, get_slot_mut, is_hidden_profile, save_profile_now};

use tauri::{AppHandle, Emitter, Manager, command};

#[command]
pub fn get_profiles(device: &str) -> Result<Vec<String>, Error> {
	Ok(get_device_profiles(device)?.into_iter().filter(|id| !is_hidden_profile(id)).collect())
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

	// We must use the mutable version of get_profile_store in order to create the store if it does not exist.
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

#[command]
pub async fn delete_profile(device: String, profile: String) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	// Pages were connected by their names before, so they have to be known before one of them is missing.
	locks.device_stores.get_page_sets(&device)?;
	locks.profile_stores.delete_profile(&device, &profile);
	// A new profile with the same name is not a page of the same set.
	let sets = locks.device_stores.get_page_sets(&device)?;
	locks.device_stores.set_page_sets(&device, sets)?;
	Ok(())
}

#[command]
pub async fn get_page_sets(device: String) -> Result<Vec<PageSet>, Error> {
	Ok(acquire_locks_mut().await.device_stores.get_page_sets(&device)?)
}

#[command]
pub async fn set_page_sets(device: String, sets: Vec<PageSet>) -> Result<Vec<PageSet>, Error> {
	Ok(acquire_locks_mut().await.device_stores.set_page_sets(&device, sets)?)
}

/// Puts actions that open the previous and the next page on the first and last touch point of profiles, unless they are used already.
#[command]
pub async fn add_page_buttons(app: AppHandle, device: String, profiles: Vec<String>) -> Result<(), Error> {
	let Some(info) = DEVICES.get(&device).map(|info| info.clone()) else {
		return Err(Error::new(format!("device {device} not found")));
	};
	if info.touchpoints < 2 {
		return Ok(());
	}
	let first = info.rows * info.columns;
	let buttons = [
		(first, "com.amansprojects.starterpack.previouspage"),
		(first + info.touchpoints - 1, "com.amansprojects.starterpack.nextpage"),
	];

	let mut locks = acquire_locks_mut().await;
	for profile in profiles {
		for (position, uuid) in buttons {
			let context = Context {
				device: device.clone(),
				profile: profile.clone(),
				controller: "Keypad".to_owned(),
				position,
			};
			if get_slot_mut(&context, &mut locks).await?.is_some() {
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
			put_instance(&context, Some(instance), &mut locks).await?;
		}
	}
	drop(locks);
	rerender_images(&app).await?;
	Ok(())
}

#[command]
pub async fn rename_profile(device: String, old_id: String, new_id: String, retain: bool) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	if !DEVICES.contains_key(&device) {
		return Err(Error::new(format!("device {device} not found")));
	}

	locks.device_stores.get_page_sets(&device)?;
	locks.profile_stores.rename_profile(&DEVICES.get(&device).unwrap(), &old_id, &new_id, retain).await?;
	if !retain {
		locks.device_stores.rename_page(&device, &old_id, &new_id)?;
		crate::assistant::drafts::note_rename(&device, &old_id, &new_id);
	}

	Ok(())
}

pub async fn rerender_images(app: &AppHandle) -> Result<(), anyhow::Error> {
	let window = app.get_webview_window("main").unwrap();
	window.emit("rerender_images", ())?;
	Ok(())
}
