pub mod applications;
pub mod deep_link;
pub mod devices;
pub mod encoder;
pub mod keypad;
pub mod misc;
pub mod property_inspector;
pub mod settings;
pub mod states;
pub mod will_appear;

use serde::Serialize;

#[derive(Serialize)]
struct Coordinates {
	row: u8,
	column: u8,
}

impl Coordinates {
	fn of(context: &crate::shared::ActionContext) -> Self {
		if context.controller == "Encoder" {
			return Self { row: 0, column: context.position };
		}
		let columns = crate::shared::DEVICES.get(&context.device).map_or(1, |device| device.columns.max(1));
		Self {
			row: context.position / columns,
			column: context.position % columns,
		}
	}
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct GenericInstancePayload {
	settings: serde_json::Value,
	coordinates: Coordinates,
	controller: String,
	state: u16,
	isInMultiAction: bool,
}

impl GenericInstancePayload {
	fn new(instance: &crate::shared::ActionInstance) -> Self {
		Self {
			settings: instance.settings.clone(),
			coordinates: Coordinates::of(&instance.context),
			controller: instance.context.controller.clone(),
			state: instance.current_state,
			isInMultiAction: instance.context.index != 0,
		}
	}
}

async fn send_to_plugin(plugin: &str, data: &impl Serialize) -> Result<(), anyhow::Error> {
	// Multi and toggle actions are a part of the app itself.
	if plugin != "opendeck" {
		super::PLUGINS.send(plugin, serde_json::to_string(data)?.into());
	}
	Ok(())
}

async fn send_to_all_plugins(data: &impl Serialize) -> Result<(), anyhow::Error> {
	let mut entries = tokio::fs::read_dir(crate::shared::config_dir().join("plugins")).await?;
	while let Ok(Some(entry)) = entries.next_entry().await {
		if let (Ok(Some(_)), Some(uuid)) = (crate::plugins::resolve_plugin_entry(&entry.path()), entry.file_name().to_str()) {
			let _ = send_to_plugin(uuid, data).await;
		}
	}
	Ok(())
}

async fn send_to_property_inspector(context: &crate::shared::ActionContext, data: &impl Serialize) -> Result<(), anyhow::Error> {
	super::PROPERTY_INSPECTORS.send(&context.to_string(), serde_json::to_string(data)?.into());
	Ok(())
}
