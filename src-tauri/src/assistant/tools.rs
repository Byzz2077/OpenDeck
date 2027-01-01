//! The tools that AI apps can use.

use super::drafts::{self, Draft, DraftProfile, Slot, Status, SuggestedPlugin};

use crate::shared::{Action, ActionContext, ActionInstance, ActionState, CATEGORIES, Context as SlotContext, DEVICES, DeviceInfo, Profile, config_dir};
use crate::store::profiles::{acquire_locks, acquire_locks_mut, get_device_profiles, get_slot, is_hidden_profile};

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Value, json};

const MULTI_ACTION: &str = "opendeck.multiaction";
const TOGGLE_ACTION: &str = "opendeck.toggleaction";
const SWITCH_PROFILE: &str = "com.amansprojects.starterpack.switchprofile";
const PREVIOUS_PAGE: &str = "com.amansprojects.starterpack.previouspage";
const NEXT_PAGE: &str = "com.amansprojects.starterpack.nextpage";
const RUN_COMMAND: &str = "com.amansprojects.starterpack.runcommand";

const CATALOGUE_URL: &str = "https://openactionapi.github.io/plugins/catalogue.json";
const HIDDEN: &str = "[hidden]";
const MAX_IMAGE_SIZE: usize = 2 * 1024 * 1024;
const MAX_SETTINGS_PAGE_SIZE: usize = 60_000;
/// The most changes that are made without asking, if the user allows small ones.
const SMALL_CHANGE: usize = 2;

pub const INSTRUCTIONS: &str = "OpenDeck controls Stream Deck devices: grids of keys that each run an action. Actions come from plugins, and keys are grouped in profiles.

You never change the user's keys directly. Changes go into a draft, which the user can open, try on the device, adjust, and then accept or deny in OpenDeck:
1. get_decks and get_profile show what there is. Profiles are given by their IDs. If the user calls one differently, that is in \"names\": use it when you talk to the user. Look for free keys, and match the style of the existing ones.
2. find_actions and get_action show what a key can do, and which settings an action takes. Do not guess settings.
3. create_draft, then edit_draft as often as needed.
4. submit_draft once it is finished, and tell the user that it is waiting in the Assistant tab.

If the user wants something changed, edit the same draft again instead of making a new one. The user may have adjusted keys in it: keep those unless asked otherwise. Settings that look like secrets are shown as [hidden]. If a plugin is missing, use search_plugins and suggest_plugin; only the user can install it.";

fn object(properties: Value, required: &[&str]) -> Value {
	json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

pub fn list() -> Value {
	let device = json!({ "type": "string", "description": "ID of the device. Can be left out if only one is connected." });
	let draft = json!({ "type": "integer", "description": "Number of the draft" });
	let slot = json!({ "type": "string", "description": "Such as \"key 1\", \"touch 1\", \"dial 1\" or \"infobar 1\". Keys are counted from the top left, row by row." });
	let settings = json!({ "type": "object", "description": "Merged into the settings that are there. null removes one." });
	let read = json!({ "readOnlyHint": true, "openWorldHint": false });
	let write = json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false });

	json!([
		{
			"name": "get_decks", "title": "See decks", "annotations": read,
			"description": "List the connected devices with their layout and profiles, and the open drafts.",
			"inputSchema": object(json!({}), &[]),
		},
		{
			"name": "get_profile", "title": "See a profile", "annotations": read,
			"description": "Show what is on each key of a profile.",
			"inputSchema": object(json!({ "device": device, "profile": { "type": "string" } }), &["profile"]),
		},
		{
			"name": "find_actions", "title": "Find actions", "annotations": read,
			"description": "List the actions of the installed plugins, or those that match a search.",
			"inputSchema": object(json!({ "query": { "type": "string", "description": "Part of the name of an action or plugin" } }), &[]),
		},
		{
			"name": "get_action", "title": "See an action", "annotations": read,
			"description": "Show how an action is set up: keys that already use it, and the source of its settings page, which shows the names and values of its settings.",
			"inputSchema": object(json!({ "action": { "type": "string", "description": "UUID of the action" } }), &["action"]),
		},
		{
			"name": "create_draft", "title": "Start a draft", "annotations": write,
			"description": "Start a new draft. It is empty until edit_draft is used.",
			"inputSchema": object(json!({
				"title": { "type": "string", "description": "What the draft does in a few words, in the language of the user" },
				"device": device,
			}), &["title"]),
		},
		{
			"name": "get_draft", "title": "See a draft", "annotations": read,
			"description": "Show a draft with its current keys, what the user wants to have changed, and which keys the user has adjusted.",
			"inputSchema": object(json!({ "draft": draft }), &["draft"]),
		},
		{
			"name": "edit_draft", "title": "Edit a draft", "annotations": write,
			"description": "Change keys of one profile in a draft. Everything that is not mentioned stays as it is. Either all changes are made, or none if one of them is not possible.",
			"inputSchema": object(json!({
				"draft": draft,
				"profile": { "type": "string", "description": "The profile to change. Names can have letters, digits, spaces and underscores, and one folder as in \"Folder/Name\"." },
				"new_profile": { "type": "boolean", "description": "Set to true to add a profile that does not exist yet" },
				"keys": { "type": "array", "minItems": 1, "items": object(json!({
					"slot": slot,
					"clear": { "type": "boolean", "description": "Remove what is there. To move a key, copy it and clear the old slot." },
					"copy_from": object(json!({ "profile": { "type": "string" }, "slot": slot }), &["slot"]),
					"action": { "type": "string", "description": "UUID of the action. Leave it out to keep the one that is there." },
					"settings": settings,
					"steps": { "type": "array", "description": format!("For {MULTI_ACTION} and {TOGGLE_ACTION}: the actions to run, in order. Replaces all existing steps."), "items": object(json!({ "action": { "type": "string" }, "settings": settings, "delay": { "type": "integer", "minimum": 0, "description": "Milliseconds to wait after this step" } }), &["action"]) },
					"title": { "type": "string", "description": "Text on the key. Empty to go back to the default." },
					"image": { "type": "string", "description": "SVG source, a data URL of an image, or empty to go back to the default. 144 by 144 is a good size." },
					"background": { "type": "string", "description": "Colour behind the image, such as #1c1b1e" },
					"title_colour": { "type": "string", "description": "Such as #ffffff" },
					"title_size": { "type": "integer", "minimum": 6, "maximum": 48 },
					"title_position": { "type": "string", "enum": ["top", "middle", "bottom"] },
					"state": { "type": "integer", "minimum": 0, "description": "For actions with several states, such as on and off: the one that the title and image are for. All of them if left out." },
				}), &["slot"]) },
			}), &["draft", "profile", "keys"]),
		},
		{
			"name": "submit_draft", "title": "Submit a draft", "annotations": write,
			"description": "Finish a draft, so that the user can decide about it.",
			"inputSchema": object(json!({
				"draft": draft,
				"summary": { "type": "string", "description": "One or two short sentences about what changes, in the language of the user" },
			}), &["draft", "summary"]),
		},
		{
			"name": "search_plugins", "title": "Search plugins", "annotations": { "readOnlyHint": true, "openWorldHint": true },
			"description": "Search the public list of open-source plugins.",
			"inputSchema": object(json!({ "query": { "type": "string" } }), &["query"]),
		},
		{
			"name": "suggest_plugin", "title": "Suggest a plugin", "annotations": write,
			"description": "Suggest a plugin from search_plugins with a draft. The user decides whether to install it. Its actions can be used after that.",
			"inputSchema": object(json!({ "draft": draft, "plugin": { "type": "string", "description": "ID of the plugin" }, "reason": { "type": "string" } }), &["draft", "plugin", "reason"]),
		},
		{
			"name": "press_key", "title": "Press a key", "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": true },
			"description": "Press a key of the profile that is currently shown, which really runs its action. Only works if the user has allowed it.",
			"inputSchema": object(json!({ "device": device, "slot": slot }), &["slot"]),
		},
	])
}

pub async fn call(client: &str, tool: &str, arguments: Value) -> Result<String> {
	fn read<T: serde::de::DeserializeOwned>(arguments: Value) -> Result<T> {
		serde_json::from_value(if arguments.is_null() { json!({}) } else { arguments }).context("invalid arguments")
	}

	let result = match tool {
		"get_decks" => get_decks().await?,
		"get_profile" => {
			#[derive(Deserialize)]
			struct Arguments {
				device: Option<String>,
				profile: String,
			}
			let arguments: Arguments = read(arguments)?;
			let device = find_device(arguments.device)?;
			visible(&arguments.profile)?;
			let profile = find_profile(&device, &arguments.profile).await?;
			let profile = acquire_locks().await.profile_stores.read_profile(&device, &profile)?;
			describe_profile(&profile, &device)
		}
		"find_actions" => {
			#[derive(Deserialize)]
			struct Arguments {
				#[serde(default)]
				query: String,
			}
			find_actions(&read::<Arguments>(arguments)?.query).await
		}
		"get_action" => {
			#[derive(Deserialize)]
			struct Arguments {
				action: String,
			}
			get_action(&read::<Arguments>(arguments)?.action).await?
		}
		"create_draft" => {
			#[derive(Deserialize)]
			struct Arguments {
				title: String,
				device: Option<String>,
			}
			let arguments: Arguments = read(arguments)?;
			let device = find_device(arguments.device)?;
			let title = arguments.title.trim().chars().take(80).collect::<String>();
			if title.is_empty() {
				bail!("the title is empty");
			}
			let draft = drafts::create(title, String::new(), client.to_owned(), device.id);
			json!({ "draft": draft.id })
		}
		"get_draft" => {
			#[derive(Deserialize)]
			struct Arguments {
				draft: u32,
			}
			get_draft(read::<Arguments>(arguments)?.draft).await?
		}
		"edit_draft" => edit_draft(read(arguments)?).await?,
		"submit_draft" => {
			#[derive(Deserialize)]
			struct Arguments {
				draft: u32,
				summary: String,
			}
			let arguments: Arguments = read(arguments)?;
			submit_draft(arguments.draft, &arguments.summary).await?
		}
		"search_plugins" => {
			#[derive(Deserialize)]
			struct Arguments {
				query: String,
			}
			search_plugins(&read::<Arguments>(arguments)?.query).await?
		}
		"suggest_plugin" => {
			#[derive(Deserialize)]
			struct Arguments {
				draft: u32,
				plugin: String,
				reason: String,
			}
			let arguments: Arguments = read(arguments)?;
			open_draft(arguments.draft)?;
			let catalogue = catalogue().await?;
			let plugin = catalogue.get(&arguments.plugin).ok_or_else(|| anyhow!("there is no plugin {} in the list", arguments.plugin))?;
			let suggestion = SuggestedPlugin {
				name: plugin["name"].as_str().unwrap_or(&arguments.plugin).to_owned(),
				id: arguments.plugin,
				reason: arguments.reason.chars().take(300).collect(),
			};
			drafts::update(arguments.draft, |draft| {
				draft.plugins.retain(|other| other.id != suggestion.id);
				draft.plugins.push(suggestion);
			})?;
			json!({ "suggested": true })
		}
		"press_key" => {
			#[derive(Deserialize)]
			struct Arguments {
				device: Option<String>,
				slot: String,
			}
			let arguments: Arguments = read(arguments)?;
			if !crate::store::get_settings().value.assistant_press_keys {
				bail!("The user has not allowed pressing keys. This can be changed in the Assistant tab of OpenDeck.");
			}
			let device = find_device(arguments.device)?;
			let slot = parse_slot(&arguments.slot, &device)?;
			let profile = acquire_locks_mut().await.device_stores.get_selected_profile(&device.id)?;
			crate::events::frontend::instances::trigger_virtual_press(slot.context(&device.id, &profile)).await?;
			json!({ "pressed": true })
		}
		_ => bail!("there is no tool {tool}"),
	};
	Ok(serde_json::to_string(&result)?)
}

fn find_device(id: Option<String>) -> Result<DeviceInfo> {
	let mut devices = DEVICES.iter().map(|device| device.clone()).collect::<Vec<_>>();
	match id {
		Some(id) => devices.into_iter().find(|device| device.id == id).ok_or_else(|| anyhow!("there is no connected device {id}")),
		None if devices.len() == 1 => Ok(devices.remove(0)),
		None if devices.is_empty() => bail!("no device is connected"),
		None => bail!("several devices are connected, so the device has to be given"),
	}
}

/// The ID of a profile that is given by its ID or its name. Returns unknown ones as they are.
async fn find_profile(device: &DeviceInfo, profile: &str) -> Result<String> {
	let profiles = acquire_locks_mut().await.device_stores.get_profiles(&device.id)?;
	Ok(profiles.find(profile).unwrap_or(profile).to_owned())
}

fn visible(profile: &str) -> Result<()> {
	if is_hidden_profile(profile) {
		bail!("use get_draft to see the profiles of a draft");
	}
	Ok(())
}

fn open_draft(id: u32) -> Result<Draft> {
	let draft = drafts::get(id)?;
	match draft.status {
		Status::Accepted => bail!("draft {id} was already accepted. Start a new one for further changes."),
		Status::Denied => bail!("draft {id} was denied by the user"),
		_ => Ok(draft),
	}
}

/// Slots are described in the same way as in the UI.
fn describe_slot(slot: &Slot, device: &DeviceInfo) -> String {
	let keys = device.rows * device.columns;
	match slot.controller.as_str() {
		"Encoder" => format!("dial {}", slot.position + 1),
		"Infobar" => format!("infobar {}", slot.position + 1),
		_ if slot.position >= keys => format!("touch {}", slot.position - keys + 1),
		_ => format!("key {}", slot.position + 1),
	}
}

fn parse_slot(text: &str, device: &DeviceInfo) -> Result<Slot> {
	let keys = device.rows * device.columns;
	let invalid = || anyhow!("{} has no slot \"{text}\"", device.name);
	let (kind, number) = text.trim().rsplit_once(' ').ok_or_else(invalid)?;
	let index = number.parse::<u8>().ok().and_then(|number| number.checked_sub(1)).ok_or_else(invalid)?;
	let (controller, count, offset) = match kind.trim().to_lowercase().as_str() {
		"key" => ("Keypad", keys, 0),
		"touch" | "touch point" => ("Keypad", device.touchpoints, keys),
		"dial" | "encoder" => ("Encoder", device.encoders, 0),
		"infobar" => ("Infobar", device.infobars, 0),
		_ => return Err(invalid()),
	};
	if index >= count {
		return Err(invalid());
	}
	Ok(Slot {
		controller: controller.to_owned(),
		position: offset + index,
	})
}

fn slots(profile: &Profile) -> impl Iterator<Item = (Slot, &Option<ActionInstance>)> {
	let of = |controller: &'static str, slots: &'static str| (controller, slots);
	[of("Keypad", "keys"), of("Encoder", "sliders"), of("Infobar", "infobars")]
		.into_iter()
		.flat_map(move |(controller, kind)| {
			let instances = match kind {
				"sliders" => &profile.sliders,
				"infobars" => &profile.infobars,
				_ => &profile.keys,
			};
			instances.iter().enumerate().map(move |(position, instance)| {
				(
					Slot {
						controller: controller.to_owned(),
						position: position as u8,
					},
					instance,
				)
			})
		})
}

/// Hides settings that look like secrets.
fn without_secrets(settings: &Value) -> Value {
	const NAMES: [&str; 8] = ["token", "password", "passwd", "secret", "apikey", "api_key", "accesskey", "credential"];
	match settings {
		Value::Object(map) => Value::Object(
			map.iter()
				.map(|(name, value)| {
					let lower = name.to_lowercase().replace('-', "_");
					let secret = NAMES.iter().any(|part| lower.contains(part)) && !matches!(value, Value::Null | Value::Bool(_)) && value != "";
					(name.clone(), if secret { json!(HIDDEN) } else { without_secrets(value) })
				})
				.collect(),
		),
		Value::Array(values) => Value::Array(values.iter().map(without_secrets).collect()),
		value => value.clone(),
	}
}

fn describe_instance(instance: &ActionInstance) -> Value {
	let mut description = json!({ "action": instance.action.uuid, "name": instance.action.name });
	let map = description.as_object_mut().unwrap();
	let state = instance.states.get(instance.current_state as usize).or(instance.states.first());
	if let Some(state) = state {
		let title = state.text_override.as_ref().filter(|title| !title.is_empty()).unwrap_or(&state.text);
		if !title.is_empty() && state.show {
			map.insert("title".to_owned(), json!(title));
		}
		if state.image_override.is_some() {
			map.insert("own_image".to_owned(), json!(true));
		}
	}
	if instance.states.len() > 1 {
		map.insert("states".to_owned(), json!(instance.states.len()));
	}
	let delays = instance.settings["delays"].as_array();
	if let Some(children) = &instance.children {
		let steps = children.iter().enumerate().map(|(index, child)| {
			let mut step = json!({ "action": child.action.uuid, "name": child.action.name, "settings": without_secrets(&child.settings) });
			if let Some(delay) = delays.and_then(|delays| delays.get(index)) {
				step["delay"] = delay.clone();
			}
			step
		});
		map.insert("steps".to_owned(), steps.collect());
	} else if instance.settings.as_object().is_some_and(|settings| !settings.is_empty()) {
		map.insert("settings".to_owned(), without_secrets(&instance.settings));
	}
	description
}

fn describe_profile(profile: &Profile, device: &DeviceInfo) -> Value {
	let mut filled = serde_json::Map::new();
	let mut free = vec![];
	for (slot, instance) in slots(profile) {
		let name = describe_slot(&slot, device);
		match instance {
			Some(instance) => {
				filled.insert(name, describe_instance(instance));
			}
			None => free.push(name),
		}
	}
	json!({ "slots": filled, "free": free })
}

async fn get_decks() -> Result<Value> {
	let mut locks = acquire_locks_mut().await;
	let mut decks = vec![];
	for device in DEVICES.iter().map(|device| device.clone()).collect::<Vec<_>>() {
		let shown = locks.device_stores.get_selected_profile(&device.id)?;
		let profiles = locks.device_stores.get_profiles(&device.id)?;
		let ids = profiles.0.iter().flat_map(|profile| &profile.pages).map(|page| page.id.clone()).collect::<Vec<_>>();
		// Most of them are called like their ID.
		let names = profiles.0.iter().flat_map(|profile| profile.pages.iter().map(|page| (page.id.clone(), profile.name_of(&page.id))));
		let names = names.filter(|(id, name)| id.replace('_', " ").to_lowercase() != name.to_lowercase()).collect::<BTreeMap<_, _>>();
		decks.push(json!({
			"device": device.id,
			"name": device.name,
			"rows": device.rows,
			"columns": device.columns,
			"touch_points": device.touchpoints,
			"dials": device.encoders,
			"infobars": device.infobars,
			"profiles": ids,
			"names": names,
			"shown": if is_hidden_profile(&shown) { "a draft".to_owned() } else { shown },
		}));
	}
	let drafts = drafts::all()
		.into_iter()
		.filter(Draft::is_open)
		.map(|draft| json!({ "draft": draft.id, "title": draft.title, "wants_changes": draft.feedback.is_some() }))
		.collect::<Vec<_>>();
	Ok(json!({ "decks": decks, "open_drafts": drafts }))
}

async fn find_actions(query: &str) -> Value {
	let query = query.to_lowercase();
	let categories = CATEGORIES.read().await;
	let mut found = BTreeMap::new();
	for (category, contents) in categories.iter() {
		let actions = contents
			.actions
			.iter()
			.filter(|action| action.visible_in_action_list)
			.filter(|action| category.to_lowercase().contains(&query) || action.name.to_lowercase().contains(&query) || action.tooltip.to_lowercase().contains(&query))
			.map(|action| {
				let mut description = json!({ "action": action.uuid, "name": action.name });
				if !action.tooltip.is_empty() && action.tooltip != action.name {
					description["description"] = json!(action.tooltip);
				}
				if action.controllers != ["Keypad"] {
					description["works_on"] = json!(action.controllers);
				}
				description
			})
			.collect::<Vec<_>>();
		if !actions.is_empty() {
			found.insert(category.clone(), actions);
		}
	}
	json!(found)
}

async fn find_action(uuid: &str) -> Result<Action> {
	let categories = CATEGORIES.read().await;
	categories
		.values()
		.flat_map(|category| &category.actions)
		.find(|action| action.uuid == uuid)
		.cloned()
		.ok_or_else(|| anyhow!("there is no action {uuid}. Use find_actions to see which ones are installed."))
}

async fn get_action(uuid: &str) -> Result<Value> {
	let action = find_action(uuid).await?;

	let mut examples: Vec<Value> = vec![];
	let locks = acquire_locks().await;
	for device in DEVICES.iter().map(|device| device.clone()).collect::<Vec<_>>() {
		for id in get_device_profiles(&device.id)?.into_iter().filter(|id| !is_hidden_profile(id)) {
			let Ok(profile) = locks.profile_stores.read_profile(&device, &id) else { continue };
			for instance in slots(&profile).filter_map(|(_, instance)| instance.as_ref()) {
				for instance in std::iter::once(instance).chain(instance.children.iter().flatten()) {
					let settings = without_secrets(&instance.settings);
					if instance.action.uuid == uuid && examples.len() < 5 && !examples.contains(&settings) {
						examples.push(settings);
					}
				}
			}
		}
	}

	let mut description = json!({
		"action": action.uuid,
		"name": action.name,
		"description": action.tooltip,
		"works_on": action.controllers,
		"can_be_a_step": action.supported_in_multi_actions,
		"states": action.states.iter().map(|state| state.name.clone()).collect::<Vec<_>>(),
		"settings_in_use": examples,
	});
	match uuid {
		SWITCH_PROFILE => {
			description["settings"] = json!({ "profile": "profile to open", "hold": "optional: profile to open when the key is held", "device": "optional: ID of another device" });
		}
		PREVIOUS_PAGE => {
			description["settings"] = json!({ "hold": "optional: profile to open when the key is held, \"Default\" if missing, nothing if empty" });
		}
		NEXT_PAGE => description["settings"] = json!({ "hold": "optional: profile to open when the key is held" }),
		MULTI_ACTION => description["note"] = json!("Runs its steps one after another. Set them with \"steps\" in edit_draft."),
		TOGGLE_ACTION => description["note"] = json!("Runs the next one of its steps each time it is pressed. Set them with \"steps\" in edit_draft."),
		_ if action.property_inspector.is_empty() => description["note"] = json!("This action has no settings."),
		_ => description["settings_page"] = json!(read_settings_page(&action)),
	}
	Ok(description)
}

/// The source of a settings page with the scripts next to it. This is the only place where the settings of an action are defined.
fn read_settings_page(action: &Action) -> String {
	let plugin_dir = config_dir().join("plugins").join(&action.plugin);
	let read = |path: &Path| -> Option<String> {
		let path = path.canonicalize().ok()?;
		path.starts_with(plugin_dir.canonicalize().ok()?).then(|| std::fs::read_to_string(path).ok())?
	};

	let page = Path::new(&action.property_inspector);
	let page = if page.is_absolute() { page.to_owned() } else { plugin_dir.join(page) };
	let mut source = read(&page).unwrap_or_default();
	let scripts = source
		.split("src=")
		.skip(1)
		.filter_map(|part| part.strip_prefix(['"', '\'']))
		.filter_map(|part| part.split(['"', '\'']).next())
		.filter(|script| script.ends_with(".js") && !script.contains("://") && !script.contains("sdpi-components"))
		.map(str::to_owned)
		.collect::<Vec<_>>();
	for script in scripts {
		// Bundled libraries are too long to be of use.
		if let Some(contents) = read(&page.with_file_name(&script)).filter(|contents| source.len() + contents.len() < MAX_SETTINGS_PAGE_SIZE) {
			source += &format!("\n\n/* {script} */\n{contents}");
		}
	}
	if source.len() > MAX_SETTINGS_PAGE_SIZE {
		source = source.chars().take(MAX_SETTINGS_PAGE_SIZE).collect::<String>() + "\n[shortened]";
	}
	source
}

async fn get_draft(id: u32) -> Result<Value> {
	let draft = drafts::get(id)?;
	let device = find_device(Some(draft.device.clone()))?;
	let changes = drafts::changes(&draft).await?;

	let mut profiles = serde_json::Map::new();
	let locks = acquire_locks().await;
	for profile in &draft.profiles {
		let contents = locks.profile_stores.read_profile(&device, &profile.id)?;
		let mut description = describe_profile(&contents, &device);
		let names = |slots: &mut dyn Iterator<Item = &Slot>| slots.map(|slot| describe_slot(slot, &device)).collect::<Vec<_>>();
		description["new_profile"] = json!(profile.new);
		description["changed"] = json!(names(&mut changes.iter().filter(|change| change.target == profile.target).map(|change| &change.slot)));
		description["adjusted_by_user"] = json!(names(&mut profile.unread.iter()));
		profiles.insert(profile.target.clone(), description);
	}
	drop(locks);

	drafts::update(id, |draft| draft.profiles.iter_mut().for_each(|profile| profile.unread.clear()))?;
	Ok(json!({
		"draft": id,
		"title": draft.title,
		"status": draft.status,
		"user_wants": draft.feedback,
		"profiles": profiles,
		"suggested_plugins": draft.plugins,
	}))
}

#[derive(Deserialize)]
struct EditArguments {
	draft: u32,
	profile: String,
	#[serde(default)]
	new_profile: bool,
	keys: Vec<KeyEdit>,
}

#[derive(Deserialize)]
struct Source {
	profile: Option<String>,
	slot: String,
}

#[derive(Deserialize)]
struct Step {
	action: String,
	#[serde(default)]
	settings: Value,
	delay: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyEdit {
	slot: String,
	#[serde(default)]
	clear: bool,
	copy_from: Option<Source>,
	action: Option<String>,
	settings: Option<Value>,
	steps: Option<Vec<Step>>,
	title: Option<String>,
	image: Option<String>,
	background: Option<String>,
	title_colour: Option<String>,
	title_size: Option<u16>,
	title_position: Option<String>,
	state: Option<usize>,
}

fn valid_profile_name(name: &str) -> bool {
	let parts = name.split('/').collect::<Vec<_>>();
	parts.len() <= 2
		&& parts
			.iter()
			.all(|part| !part.trim().is_empty() && part.len() <= 60 && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' '))
}

/// Finds what an item of a list was before it was edited, as items may have been moved or removed.
fn counterpart<'a>(item: &Value, index: usize, count: usize, previous: &[&'a Value]) -> &'a Value {
	let is_same = |other: &&&Value| without_secrets(other) == *item;
	let at_index = previous.get(index);
	at_index
		.filter(is_same)
		.or_else(|| previous.iter().find(is_same))
		// It was edited, so it can only be told apart by its place.
		.or(at_index.filter(|_| previous.len() == count))
		.copied()
		.unwrap_or(&Value::Null)
}

/// Puts the real values back in place of those that were hidden when the settings were read.
fn with_secrets(value: &Value, current: &Value) -> Result<Value> {
	Ok(match value {
		Value::String(text) if text == HIDDEN => {
			if current.is_null() {
				bail!("there is no value behind {HIDDEN} there. Leave it out, or ask the user to enter it in OpenDeck.");
			}
			current.clone()
		}
		Value::Object(map) => Value::Object(
			map.iter()
				.map(|(name, value)| Ok((name.clone(), with_secrets(value, &current[name]).with_context(|| name.clone())?)))
				.collect::<Result<_>>()?,
		),
		Value::Array(values) => {
			let previous = current.as_array().map(|items| items.iter().collect::<Vec<_>>()).unwrap_or_default();
			let items = values.iter().enumerate();
			items
				.map(|(index, value)| with_secrets(value, counterpart(value, index, values.len(), &previous)))
				.collect::<Result<_>>()?
		}
		value => value.clone(),
	})
}

fn merge_settings(settings: &mut Value, changes: &Value) -> Result<()> {
	if changes.is_null() {
		return Ok(());
	}
	if !changes.is_object() {
		bail!("settings have to be an object");
	}
	let changes = with_secrets(changes, settings)?;
	if !settings.is_object() {
		*settings = json!({});
	}
	json_patch::merge(settings, &changes);
	Ok(())
}

fn valid_colour(colour: &str) -> Result<String> {
	if colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit()) {
		Ok(colour.to_owned())
	} else {
		bail!("{colour} is not a colour such as #1c1b1e")
	}
}

fn read_image(image: &str) -> Result<Option<String>> {
	use base64::Engine;
	let image = image.trim();
	if image.is_empty() {
		return Ok(None);
	}
	if image.len() > MAX_IMAGE_SIZE {
		bail!("the image is too large");
	}
	if image.starts_with("<svg") || image.starts_with("<?xml") {
		// Standalone SVG files aren't rendered without a namespace.
		let image = if image.contains("http://www.w3.org/2000/svg") {
			image.to_owned()
		} else {
			image.replacen("<svg", r#"<svg xmlns="http://www.w3.org/2000/svg""#, 1)
		};
		return Ok(Some(format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(image))));
	}
	if ["png", "jpeg", "webp", "gif", "svg+xml"].iter().any(|kind| image.starts_with(&format!("data:image/{kind};base64,"))) {
		return Ok(Some(image.to_owned()));
	}
	bail!("an image has to be SVG source or a data URL with base64")
}

fn new_instance(mut action: Action, context: ActionContext) -> ActionInstance {
	if context.controller == "Encoder" {
		let _ = crate::shared::initialise_encoder_layout(&mut action, None);
	}
	ActionInstance {
		states: action.states.clone(),
		children: matches!(action.uuid.as_str(), MULTI_ACTION | TOGGLE_ACTION).then(Vec::new),
		action,
		context,
		current_state: 0,
		settings: json!({}),
	}
}

async fn set_steps(instance: &mut ActionInstance, steps: &[Step]) -> Result<()> {
	let toggle = instance.action.uuid == TOGGLE_ACTION;
	let Some(previous) = &instance.children else {
		bail!("only {MULTI_ACTION} and {TOGGLE_ACTION} have steps");
	};

	let mut children = vec![];
	for (index, step) in steps.iter().enumerate() {
		let action = find_action(&step.action).await?;
		if matches!(action.uuid.as_str(), MULTI_ACTION | TOGGLE_ACTION) || (!toggle && !action.supported_in_multi_actions) {
			bail!("{} cannot be a step", action.name);
		}
		let context = ActionContext {
			index: index as u16 + 1,
			..instance.context.clone()
		};
		let mut child = new_instance(action, context);
		// Steps are replaced, but their secrets were hidden when they were read, and have to be taken from the previous ones.
		// Those with another action only keep their place in the list.
		let previous = previous.iter().map(|old| if old.action.uuid == step.action { &old.settings } else { &Value::Null }).collect::<Vec<_>>();
		let settings = with_secrets(&step.settings, counterpart(&step.settings, index, steps.len(), &previous));
		merge_settings(&mut child.settings, &settings.with_context(|| format!("step {}", index + 1))?)?;
		children.push(child);
	}

	if toggle {
		// Each step has a look of its own.
		instance.states.resize(
			children.len().max(1),
			ActionState {
				image: "opendeck/toggle-action.png".to_owned(),
				..Default::default()
			},
		);
		instance.current_state = 0;
	} else {
		instance.settings["delays"] = steps.iter().map(|step| step.delay.unwrap_or(100)).collect();
	}
	instance.children = Some(children);
	Ok(())
}

/// Work out what a slot looks like after an edit.
async fn edit_instance(edit: &KeyEdit, context: &SlotContext, mut instance: Option<ActionInstance>) -> Result<Option<ActionInstance>> {
	if let Some(uuid) = &edit.action
		&& instance.as_ref().is_none_or(|instance| &instance.action.uuid != uuid)
	{
		let action = find_action(uuid).await?;
		if !action.controllers.contains(&context.controller) {
			bail!("{} does not work there, only on {}", action.name, action.controllers.join(", "));
		}
		instance = Some(new_instance(action, ActionContext::from_context(context.clone(), 0)));
	}
	let Some(mut instance) = instance else {
		if edit.clear || edit.copy_from.is_some() {
			return Ok(None);
		}
		bail!("there is nothing in this slot yet, so an action has to be given");
	};

	if let Some(settings) = &edit.settings {
		merge_settings(&mut instance.settings, settings)?;
	}
	if let Some(steps) = &edit.steps {
		set_steps(&mut instance, steps).await?;
	}

	let count = instance.states.len();
	if edit.state.is_some_and(|state| state >= count) {
		bail!("the action only has {count} states");
	}
	let image = edit.image.as_deref().map(read_image).transpose()?;
	for (index, state) in instance.states.iter_mut().enumerate() {
		if edit.state.is_some_and(|state| state != index) {
			continue;
		}
		if let Some(title) = &edit.title {
			state.text_override = Some(title.clone()).filter(|title| !title.is_empty());
			state.show |= !title.is_empty();
		}
		if let Some(image) = &image {
			state.image_override = image.clone();
		}
		if let Some(colour) = &edit.background {
			state.background_colour = valid_colour(colour)?;
		}
		if let Some(colour) = &edit.title_colour {
			state.colour = valid_colour(colour)?;
		}
		if let Some(size) = edit.title_size {
			state.size = crate::shared::FontSize(size.clamp(6, 48));
		}
		if let Some(position) = &edit.title_position {
			if !["top", "middle", "bottom"].contains(&position.as_str()) {
				bail!("the position of a title is top, middle or bottom");
			}
			state.alignment = position.clone();
		}
	}
	Ok(Some(instance))
}

async fn edit_draft(arguments: EditArguments) -> Result<Value> {
	let draft = open_draft(arguments.draft)?;
	let device = find_device(Some(draft.device.clone()))?;
	let target = &find_profile(&device, arguments.profile.trim()).await?;
	let known = draft.profiles.iter().any(|profile| &profile.target == target);
	if !known && !drafts::profile_exists(&device.id, target) {
		if !arguments.new_profile {
			bail!("there is no profile {target}. Set new_profile to add it.");
		}
		if !valid_profile_name(target) {
			bail!("{target} is not a valid name for a profile");
		}
	}
	visible(target)?;

	let slots = arguments.keys.iter().map(|edit| parse_slot(&edit.slot, &device)).collect::<Result<Vec<_>>>()?;
	if let Some(profile) = draft.profiles.iter().find(|profile| &profile.target == target) {
		let adjusted = slots.iter().filter(|slot| profile.unread.contains(slot)).map(|slot| describe_slot(slot, &device)).collect::<Vec<_>>();
		if !adjusted.is_empty() {
			bail!("the user has adjusted {} in this draft. Use get_draft to see it first.", adjusted.join(", "));
		}
	}

	let profile = drafts::open_profile(&draft, target).await?;
	let draft = drafts::get(draft.id)?;

	// Everything is read before anything is written, so that keys can be swapped, and nothing is changed if one edit is invalid.
	let mut results: Vec<(SlotContext, Option<ActionInstance>)> = vec![];
	for (edit, slot) in arguments.keys.iter().zip(&slots) {
		let context = slot.context(&device.id, &profile.id);
		// Several edits of one slot build on each other, such as one for each state of an action.
		let earlier = results.iter().position(|(other, _)| *other == context);
		let instance = match earlier {
			Some(index) if !edit.clear && edit.copy_from.is_none() => results[index].1.take(),
			_ => read_slot(edit, &context, &draft, &profile, &device).await.with_context(|| edit.slot.clone())?,
		};
		let instance = edit_instance(edit, &context, instance).await.with_context(|| edit.slot.clone())?;
		match earlier {
			Some(index) => results[index].1 = instance,
			None => results.push((context, instance)),
		}
	}

	let mut locks = acquire_locks_mut().await;
	for (context, instance) in results {
		drafts::put_instance(&context, instance, &mut locks).await?;
	}
	let shown = locks.device_stores.get_selected_profile(&device.id)? == profile.id;
	drop(locks);

	drafts::update(draft.id, |draft| {
		draft.status = Status::Working;
		if let Some(profile) = draft.profiles.iter_mut().find(|other| other.id == profile.id) {
			profile.edited.extend(slots);
		}
	})?;
	if shown {
		super::notify_profiles();
	}
	Ok(json!({ "edited": arguments.keys.iter().map(|edit| edit.slot.clone()).collect::<Vec<_>>() }))
}

/// Get what an edit starts from: another key if it is copied, or else what is there already.
async fn read_slot(edit: &KeyEdit, context: &SlotContext, draft: &Draft, profile: &DraftProfile, device: &DeviceInfo) -> Result<Option<ActionInstance>> {
	let source_profile = match edit.copy_from.as_ref().and_then(|source| source.profile.as_ref()) {
		Some(target) => Some(find_profile(device, target).await?),
		None => None,
	};
	let locks = acquire_locks().await;
	if let Some(source) = &edit.copy_from {
		let slot = parse_slot(&source.slot, device)?;
		if slot.controller != context.controller {
			bail!("a {} cannot be copied to a {}", slot.controller, context.controller);
		}
		// Prefer the version in the draft, as it may have been changed already.
		let id = match &source_profile {
			None => profile.id.clone(),
			Some(target) => {
				visible(target)?;
				draft
					.profiles
					.iter()
					.find(|profile| &profile.target == target)
					.map_or_else(|| target.clone(), |profile| profile.id.clone())
			}
		};
		let copied = locks.profile_stores.read_profile(device, &id)?;
		let Some(mut instance) = slots(&copied).find(|(other, _)| *other == slot).and_then(|(_, instance)| instance.clone()) else {
			bail!("there is nothing in {}", source.slot);
		};
		drafts::detach(&mut instance, context);
		return Ok(Some(instance));
	}
	Ok(if edit.clear { None } else { get_slot(context, &locks).await?.clone() })
}

async fn submit_draft(id: u32, summary: &str) -> Result<Value> {
	let draft = open_draft(id)?;
	let changes = drafts::changes(&draft).await?;
	if changes.is_empty() && draft.plugins.is_empty() {
		bail!("the draft does not change anything yet");
	}
	drafts::update(id, |draft| {
		draft.status = Status::Ready;
		draft.summary = summary.trim().chars().take(400).collect();
		draft.feedback = None;
	})?;

	if crate::store::get_settings().value.assistant_small_changes && is_small(&draft, &changes).await? {
		drafts::accept(id, &changes, true).await?;
		return Ok(json!({ "status": "accepted", "note": "The user allows small changes without being asked, so this is on the deck already. It can be undone in the Assistant tab of OpenDeck." }));
	}
	Ok(json!({ "status": "waiting for the user", "note": "The user can now try, accept or deny it in the Assistant tab of OpenDeck." }))
}

async fn is_small(draft: &Draft, changes: &[drafts::Change]) -> Result<bool> {
	if changes.len() > SMALL_CHANGE || !draft.plugins.is_empty() || changes.iter().any(|change| change.conflict) || draft.profiles.iter().any(|profile| profile.new) {
		return Ok(false);
	}
	let shown = acquire_locks_mut().await.device_stores.get_selected_profile(&draft.device)?;
	let locks = acquire_locks().await;
	for change in changes {
		let Some(profile) = draft.profiles.iter().find(|profile| profile.target == change.target) else {
			return Ok(false);
		};
		// The user is looking at it, so they should decide.
		if shown == profile.id {
			return Ok(false);
		}
		// Commands can do anything, so they are always shown to the user.
		if let Some(instance) = get_slot(&change.slot.context(&draft.device, &profile.id), &locks).await?
			&& std::iter::once(instance).chain(instance.children.iter().flatten()).any(|instance| instance.action.uuid == RUN_COMMAND)
		{
			return Ok(false);
		}
	}
	Ok(true)
}

async fn catalogue() -> Result<serde_json::Map<String, Value>> {
	reqwest::get(CATALOGUE_URL).await?.error_for_status()?.json().await.context("the plugin list could not be loaded")
}

async fn search_plugins(query: &str) -> Result<Value> {
	let words = query.to_lowercase().split_whitespace().map(str::to_owned).collect::<Vec<_>>();
	let installed = config_dir().join("plugins");
	let found = catalogue()
		.await?
		.into_iter()
		.filter(|(id, plugin)| {
			let text = format!("{id} {} {}", plugin["name"].as_str().unwrap_or_default(), plugin["description"].as_str().unwrap_or_default()).to_lowercase();
			words.iter().all(|word| text.contains(word))
		})
		.take(20)
		.map(|(id, plugin)| {
			let installed = !id.contains(['/', '\\']) && installed.join(format!("{id}.sdPlugin")).exists();
			json!({ "plugin": id, "name": plugin["name"], "author": plugin["author"], "description": plugin["description"], "repository": plugin["repository"], "installed": installed })
		})
		.collect::<Vec<_>>();
	Ok(json!(found))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn device() -> DeviceInfo {
		serde_json::from_value(json!({ "id": "xx-1", "name": "Deck", "rows": 2, "columns": 4, "encoders": 0, "touchpoints": 2, "infobars": 1, "type": 9 })).unwrap()
	}

	#[test]
	fn slots_have_the_same_name_in_both_directions() {
		for name in ["key 1", "key 8", "touch 1", "touch 2", "infobar 1"] {
			assert_eq!(describe_slot(&parse_slot(name, &device()).unwrap(), &device()), name);
		}
		assert_eq!(parse_slot("Touch 2", &device()).unwrap().position, 9);
	}

	#[test]
	fn slots_outside_of_the_device_are_refused() {
		for name in ["key 0", "key 9", "touch 3", "dial 1", "infobar 2", "key", "key x", ""] {
			assert!(parse_slot(name, &device()).is_err(), "{name}");
		}
	}

	#[test]
	fn secrets_are_hidden_and_never_written_back() {
		let mut settings = json!({ "url": "https://example.com", "accessToken": "abc", "nested": { "api-key": "def", "list": [{ "password": "ghi" }] }, "useToken": true });
		let shown = without_secrets(&settings);
		assert_eq!(
			shown,
			json!({ "url": "https://example.com", "accessToken": HIDDEN, "nested": { "api-key": HIDDEN, "list": [{ "password": HIDDEN }] }, "useToken": true })
		);

		merge_settings(&mut settings, &json!({ "url": "https://example.org", "accessToken": HIDDEN, "nested": { "api-key": HIDDEN } })).unwrap();
		assert_eq!(settings["url"], "https://example.org");
		assert_eq!(settings["accessToken"], "abc");
		assert_eq!(settings["nested"]["api-key"], "def");
	}

	#[test]
	fn secrets_in_lists_are_kept() {
		let accounts = json!([{ "name": "A", "password": "abc" }, { "name": "B", "password": "def" }]);
		let mut settings = json!({ "accounts": accounts });
		let mut shown = without_secrets(&settings);
		shown["accounts"][1]["name"] = json!("C");
		merge_settings(&mut settings, &shown).unwrap();
		assert_eq!(settings, json!({ "accounts": [{ "name": "A", "password": "abc" }, { "name": "C", "password": "def" }] }));
	}

	#[test]
	fn secrets_stay_with_their_item() {
		let item = |name: &str, password: &str| json!({ "name": name, "password": password });
		let current = json!([item("A", "abc"), item("B", "def"), item("B", "ghi")]);
		let moved = json!([item("B", HIDDEN), item("A", HIDDEN)]);
		assert_eq!(with_secrets(&moved, &current).unwrap(), json!([item("B", "def"), item("A", "abc")]));
		assert_eq!(with_secrets(&without_secrets(&current), &current).unwrap(), current);
		// It is not clear which one this was.
		assert!(with_secrets(&json!([item("C", HIDDEN)]), &current).is_err());
	}

	#[test]
	fn hidden_values_are_never_saved() {
		let mut settings = json!({ "accounts": [] });
		for changes in [json!({ "token": HIDDEN }), json!({ "accounts": [{ "password": HIDDEN }] })] {
			assert!(merge_settings(&mut settings, &changes).is_err());
		}
		assert_eq!(settings, json!({ "accounts": [] }));
	}

	#[test]
	fn settings_are_merged() {
		let mut settings = json!({ "a": 1, "b": 2 });
		merge_settings(&mut settings, &json!({ "b": null, "c": 3 })).unwrap();
		assert_eq!(settings, json!({ "a": 1, "c": 3 }));
		assert!(merge_settings(&mut settings, &json!("text")).is_err());
	}

	#[test]
	fn profile_names_are_checked() {
		for name in ["Music", "Music_2", "Folder/Music 2"] {
			assert!(valid_profile_name(name), "{name}");
		}
		for name in ["", " ", "~draft-1/1", "../Music", "a/b/c", "a.b", "a\\b"] {
			assert!(!valid_profile_name(name), "{name}");
		}
	}

	#[test]
	fn svg_images_get_a_namespace() {
		use base64::Engine;
		let decode = |url: String| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(url.split_once(',').unwrap().1).unwrap()).unwrap();
		let with_namespace = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1"/>"#;
		assert_eq!(decode(read_image(r#"<svg width="1"/>"#).unwrap().unwrap()), with_namespace);
		assert_eq!(decode(read_image(with_namespace).unwrap().unwrap()), with_namespace);
		assert!(read_image("https://example.com/image.png").is_err());
	}

	#[test]
	fn tools_are_described_completely() {
		for tool in list().as_array().unwrap() {
			assert!(tool["description"].as_str().is_some_and(|text| !text.is_empty()));
			let schema = &tool["inputSchema"];
			for name in schema["required"].as_array().unwrap() {
				assert!(schema["properties"].get(name.as_str().unwrap()).is_some(), "{}: {name}", tool["name"]);
			}
		}
	}
}
