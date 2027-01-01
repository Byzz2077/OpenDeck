use super::Error;

use crate::assistant::drafts::note_user_edit;
use crate::key_drawing::Animation;
use crate::pictures;
use crate::shared::{Action, ActionContext, ActionInstance, ActionState, Context};
use crate::store::profiles::{LocksMut, acquire_locks, acquire_locks_mut, get_instance_mut, get_slot, get_slot_mut, save_profile};

use std::sync::LazyLock;

use dashmap::DashMap;
use tauri::{AppHandle, Emitter, Manager, command};
use tokio::fs::remove_dir_all;

#[command]
pub async fn create_instance(app: AppHandle, mut action: Action, context: Context) -> Result<Option<ActionInstance>, Error> {
	if !action.controllers.contains(&context.controller) {
		return Ok(None);
	}

	if context.controller == "Encoder" {
		let _ = crate::shared::initialise_encoder_layout(&mut action, None);
	}

	let mut locks = acquire_locks_mut().await;
	note_user_edit(&context);
	let slot = get_slot_mut(&context, &mut locks).await?;

	if let Some(parent) = slot {
		let Some(children) = &mut parent.children else { return Ok(None) };
		let index = match children.last() {
			None => 1,
			Some(instance) => instance.context.index + 1,
		};

		let instance = ActionInstance {
			action: action.clone(),
			context: ActionContext::from_context(context.clone(), index),
			states: action.states.clone(),
			current_state: 0,
			settings: serde_json::Value::Object(serde_json::Map::new()),
			children: None,
		};
		children.push(instance.clone());

		if parent.action.uuid == "opendeck.toggleaction" && parent.states.len() < children.len() {
			parent.states.push(crate::shared::ActionState {
				image: "opendeck/toggle-action.png".to_owned(),
				..Default::default()
			});
			let _ = update_state(&app, parent.context.clone(), &mut locks).await;
		}

		save_profile(&context.device, &context.profile, &mut locks).await?;
		drop(locks);
		let _ = crate::events::outbound::will_appear::will_appear(&instance).await;

		let locks = acquire_locks().await;
		let slot = get_slot(&context, &locks).await?.clone();
		Ok(slot)
	} else {
		let instance = ActionInstance {
			action: action.clone(),
			context: ActionContext::from_context(context.clone(), 0),
			states: action.states.clone(),
			current_state: 0,
			settings: serde_json::Value::Object(serde_json::Map::new()),
			children: if matches!(action.uuid.as_str(), "opendeck.multiaction" | "opendeck.toggleaction") {
				Some(vec![])
			} else {
				None
			},
		};

		*slot = Some(instance.clone());
		let slot = slot.clone();

		save_profile(&context.device, &context.profile, &mut locks).await?;
		let _ = crate::events::outbound::will_appear::will_appear(&instance).await;

		Ok(slot)
	}
}

/// Copies the picture and title that the user has chosen, along with how they are shown.
fn keep_look(from: &ActionInstance, to: &mut ActionInstance) {
	for (index, state) in to.states.iter_mut().enumerate() {
		let Some(old) = from.states.get(index).or(from.states.last()) else { return };
		if old.image_override.is_some() {
			state.image_override = old.image_override.clone();
			state.image_scale = old.image_scale;
			(state.image_x, state.image_y) = (old.image_x, old.image_y);
			state.background_colour = old.background_colour.clone();
		}
		if old.text_override.as_ref().is_some_and(|text| !text.is_empty()) {
			*state = ActionState {
				image: state.image.clone(),
				image_override: state.image_override.clone(),
				image_overlay: state.image_overlay.clone(),
				image_scale: state.image_scale,
				image_x: state.image_x,
				image_y: state.image_y,
				background_colour: state.background_colour.clone(),
				name: state.name.clone(),
				text: state.text.clone(),
				..old.clone()
			};
		}
	}
}

/// Put an action in a slot in place of the one it has. The picture and title are kept if the user has chosen them.
#[command]
pub async fn replace_instance(app: AppHandle, action: Action, context: Context) -> Result<Option<ActionInstance>, Error> {
	if !action.controllers.contains(&context.controller) {
		return Ok(None);
	}

	let Some(old) = get_slot(&context, &acquire_locks().await).await?.clone() else {
		return create_instance(app, action, context).await;
	};
	// The files of the look have to be copied before the instance they belong to is removed.
	let mut look = old.clone();
	look.states = action.states.clone();
	look.children = None;
	keep_look(&old, &mut look);
	pictures::detach(&mut look);

	remove_instance(old.context.clone()).await?;
	if create_instance(app, action, context.clone()).await?.is_none() {
		return Ok(None);
	}

	let mut locks = acquire_locks_mut().await;
	let slot = get_slot_mut(&context, &mut locks).await?;
	if let Some(instance) = slot {
		// The plugin may have changed the state in the meantime, so only the chosen parts are replaced.
		keep_look(&look, instance);
	}
	save_profile(&context.device, &context.profile, &mut locks).await?;
	Ok(get_slot_mut(&context, &mut locks).await?.clone())
}

#[command]
pub async fn move_instance(source: Context, destination: Context, retain: bool) -> Result<Option<ActionInstance>, Error> {
	if source.controller != destination.controller {
		return Ok(None);
	}

	{
		let locks = crate::store::profiles::acquire_locks().await;
		let dst = crate::store::profiles::get_slot(&destination, &locks).await?;
		if dst.is_some() {
			return Ok(None);
		}
	}

	let mut locks = acquire_locks_mut().await;
	let src = get_slot_mut(&source, &mut locks).await?;

	let Some(mut new) = src.clone() else {
		return Ok(None);
	};
	pictures::relocate(&mut new, ActionContext::from_context(destination.clone(), 0));
	if let Some(children) = &mut new.children {
		for (index, instance) in children.iter_mut().enumerate() {
			pictures::relocate(instance, ActionContext::from_context(destination.clone(), index as u16 + 1));
			for (i, state) in instance.states.iter_mut().enumerate() {
				if !instance.action.states[i].image.is_empty() {
					state.image = instance.action.states[i].image.clone();
				} else {
					state.image = instance.action.icon.clone();
				}
			}
		}
	}

	let dst = get_slot_mut(&destination, &mut locks).await?;
	*dst = Some(new.clone());
	note_user_edit(&destination);

	if !retain {
		note_user_edit(&source);
		let src = get_slot_mut(&source, &mut locks).await?;
		if let Some(old) = src {
			let _ = crate::events::outbound::will_appear::will_disappear(old, true).await;
			if let Some(children) = &old.children {
				for child in children {
					let _ = crate::events::outbound::will_appear::will_disappear(child, false).await;
					let _ = remove_dir_all(pictures::directory(&child.context)).await;
				}
			}
			let _ = remove_dir_all(pictures::directory(&old.context)).await;
		}
		*src = None;
	}

	let _ = crate::events::outbound::will_appear::will_appear(&new).await;
	if let Some(children) = &new.children {
		for child in children {
			let _ = crate::events::outbound::will_appear::will_appear(child).await;
		}
	}

	save_profile(&destination.device, &destination.profile, &mut locks).await?;

	Ok(Some(new))
}

#[command]
pub async fn remove_instance(context: ActionContext) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	note_user_edit(&(&context).into());
	let slot = get_slot_mut(&(&context).into(), &mut locks).await?;
	let Some(instance) = slot else {
		return Ok(());
	};

	if instance.context == context {
		let _ = crate::events::outbound::will_appear::will_disappear(instance, true).await;
		if let Some(children) = &instance.children {
			for child in children {
				let _ = crate::events::outbound::will_appear::will_disappear(child, true).await;
				let _ = remove_dir_all(pictures::directory(&child.context)).await;
			}
		}
		let _ = remove_dir_all(pictures::directory(&instance.context)).await;
		*slot = None;
	} else {
		let children = instance.children.as_mut().unwrap();
		for (index, child) in children.iter().enumerate() {
			if child.context == context {
				let _ = crate::events::outbound::will_appear::will_disappear(child, true).await;
				let _ = remove_dir_all(pictures::directory(&child.context)).await;
				children.remove(index);

				if instance.action.uuid == "opendeck.multiaction"
					&& let Some(settings) = instance.settings.as_object_mut()
					&& let Some(delays) = settings.get_mut("delays").and_then(|v| v.as_array_mut())
				{
					if index == 0 {
						if !delays.is_empty() {
							delays.remove(0);
						}
					} else if index - 1 < delays.len() {
						delays.remove(index - 1);
					}
				}

				break;
			}
		}
		if instance.action.uuid == "opendeck.toggleaction" {
			if instance.current_state as usize >= children.len() {
				instance.current_state = if children.is_empty() { 0 } else { children.len() as u16 - 1 };
			}
			if !children.is_empty() {
				instance.states.pop();
				let _ = update_state(crate::APP_HANDLE.get().unwrap(), instance.context.clone(), &mut locks).await;
			}
		}
	}

	save_profile(&context.device, &context.profile, &mut locks).await?;

	Ok(())
}

#[derive(Clone, serde::Serialize)]
struct UpdateStateEvent {
	context: ActionContext,
	contents: Option<ActionInstance>,
}

pub async fn update_state(app: &AppHandle, context: ActionContext, locks: &mut LocksMut<'_>) -> Result<(), anyhow::Error> {
	let window = app.get_webview_window("main").unwrap();
	window.emit(
		"update_state",
		UpdateStateEvent {
			contents: get_instance_mut(&context, locks).await?.cloned(),
			context,
		},
	)?;
	Ok(())
}

#[command]
pub async fn set_state(context: ActionContext, index: u16, state: ActionState) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	note_user_edit(&(&context).into());
	let reference = get_instance_mut(&context, &mut locks).await?.unwrap();
	let current = std::mem::replace(&mut reference.states[index as usize], state).image_override;
	let image = &mut reference.states[index as usize].image_override;
	if *image != current && image.as_ref().is_some_and(|image| pictures::is_missing(&context, image)) {
		// The picture was replaced right before this change was made, so the change does not know about it.
		*image = current;
	}
	let clone = reference.clone();
	save_profile(&context.device, &context.profile, &mut locks).await?;
	if let Some(instance) = get_instance_mut(&context, &mut locks).await? {
		pictures::remove_unused(instance);
	}
	crate::events::outbound::states::title_parameters_did_change(&clone, index).await?;
	Ok(())
}

/// Use an animated picture for a state of an instance. Returns false if the picture does not move.
#[command]
pub async fn set_animated_picture(app: AppHandle, context: ActionContext, index: u16, image: String) -> Result<bool, Error> {
	let animation = tokio::task::spawn_blocking(move || pictures::import_animation(&pictures::decode_data_url(&image)?, index as usize));
	let Some(animation) = animation.await.map_err(anyhow::Error::from)?? else {
		return Ok(false);
	};

	let mut locks = acquire_locks_mut().await;
	// This can take a while, so the instance may have been removed in the meantime.
	let Some(state) = get_instance_mut(&context, &mut locks).await?.and_then(|instance| instance.states.get_mut(index as usize)) else {
		pictures::discard(&animation);
		return Ok(true);
	};
	state.image_override = Some(animation.to_string_lossy().into_owned());
	(state.image_scale, state.image_x, state.image_y) = (100, 0.0, 0.0);
	note_user_edit(&(&context).into());
	save_profile(&context.device, &context.profile, &mut locks).await?;
	if let Some(instance) = get_instance_mut(&context, &mut locks).await? {
		pictures::remove_unused(instance);
	}
	update_state(&app, context, &mut locks).await?;
	Ok(true)
}

/// Change the settings of an instance from the app, for actions that it provides an editor for.
#[command]
pub async fn set_instance_settings(app: AppHandle, context: ActionContext, settings: serde_json::Value) -> Result<(), Error> {
	let mut locks = acquire_locks_mut().await;
	note_user_edit(&(&context).into());
	let Some(instance) = get_instance_mut(&context, &mut locks).await? else {
		return Ok(());
	};
	instance.settings = settings;
	let _ = crate::events::outbound::settings::did_receive_settings(instance, false).await;
	save_profile(&context.device, &context.profile, &mut locks).await?;
	update_state(&app, context, &mut locks).await?;
	Ok(())
}

#[command]
pub async fn set_child_delay(parent_context: ActionContext, index: usize, delay_ms: u64) -> Result<serde_json::Value, Error> {
	let mut locks = acquire_locks_mut().await;
	note_user_edit(&(&parent_context).into());
	let Some(parent) = get_instance_mut(&parent_context, &mut locks).await? else {
		return Ok(serde_json::Value::Null);
	};

	let delays = parent.settings.get_mut("delays").and_then(|v| v.as_array_mut());
	if let Some(arr) = delays {
		if arr.len() <= index {
			arr.resize(index + 1, serde_json::json!(100));
		}
		arr[index] = serde_json::json!(delay_ms);
	} else {
		if !parent.settings.is_object() {
			parent.settings = serde_json::Value::Object(serde_json::Map::new());
		}
		let map = parent.settings.as_object_mut().unwrap();
		let mut arr = vec![serde_json::json!(100); index + 1];
		arr[index] = serde_json::json!(delay_ms);
		map.insert("delays".to_string(), serde_json::Value::Array(arr));
	}
	let parent_settings = parent.settings.clone();

	save_profile(&parent_context.device, &parent_context.profile, &mut locks).await?;
	Ok(parent_settings)
}

/// The latest image of each slot that has been shown and its animation, so that a profile can be shown again before the window has drawn it.
static LATEST_IMAGES: LazyLock<DashMap<Context, (String, Option<Animation>)>> = LazyLock::new(DashMap::new);

/// Shows a profile that was just selected, as far as its images are known. The window draws the rest, and anything that has changed.
/// Slots without a known image keep the previous one until then, as clearing them first would make the device flicker.
pub async fn show_latest_images(profile: &crate::shared::Profile, device: &str) {
	let slots = [("Keypad", &profile.keys), ("Encoder", &profile.sliders), ("Infobar", &profile.infobars)];
	for (controller, instances) in slots {
		for (position, instance) in instances.iter().enumerate() {
			let context = Context {
				device: device.to_owned(),
				profile: profile.id.clone(),
				controller: controller.to_owned(),
				position: position as u8,
			};
			let latest = LATEST_IMAGES.get(&context).map(|latest| latest.clone()).filter(|_| instance.is_some());
			if instance.is_none() || latest.is_some() {
				let (image, animation) = latest.unzip();
				send_image(context, image, animation.flatten()).await;
			} else {
				crate::animations::stop(&context).await;
			}
		}
	}
}

/// Forgets the images of a profile that no longer exists.
pub fn forget_images(device: &str, profile: &str) {
	LATEST_IMAGES.retain(|context, _| context.device != device || context.profile != profile);
}

/// Shows an image on the device. Temporary ones, such as those of pressed keys, are not shown again later.
#[command]
pub async fn update_image(context: Context, image: Option<String>, animation: Option<Animation>, temporary: bool) {
	match &image {
		Some(image) if !temporary => drop(LATEST_IMAGES.insert(context.clone(), (image.clone(), animation.clone()))),
		Some(_) => (),
		None => drop(LATEST_IMAGES.remove(&context)),
	}
	send_image(context, image, animation).await;
}

async fn send_image(context: Context, image: Option<String>, animation: Option<Animation>) {
	if Some(&context.profile) != crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(&context.device).ok().as_ref() {
		return;
	}

	if let Err(error) = crate::animations::show(context, image, animation).await {
		log::warn!("Failed to update device image: {}", error);
	}
}

#[command]
pub async fn trigger_virtual_press(context: Context) -> Result<(), Error> {
	let event = || crate::events::inbound::PayloadEvent {
		payload: crate::events::inbound::devices::PressPayload {
			device: context.device.clone(),
			position: context.position,
		},
	};
	match context.controller.as_str() {
		"Keypad" => {
			crate::events::inbound::devices::key_down(event()).await?;
			tokio::time::sleep(std::time::Duration::from_millis(100)).await;
			crate::events::inbound::devices::key_up(event()).await?;
		}
		"Encoder" => {
			crate::events::inbound::devices::encoder_down(event()).await?;
			tokio::time::sleep(std::time::Duration::from_millis(100)).await;
			crate::events::inbound::devices::encoder_up(event()).await?;
		}
		_ => {}
	}

	Ok(())
}

#[derive(Clone, serde::Serialize)]
struct KeyMovedEvent {
	context: Context,
	pressed: bool,
}

pub async fn key_moved(app: &AppHandle, context: Context, pressed: bool) -> Result<(), anyhow::Error> {
	let window = app.get_webview_window("main").unwrap();
	window.emit("key_moved", KeyMovedEvent { context, pressed })?;
	Ok(())
}
