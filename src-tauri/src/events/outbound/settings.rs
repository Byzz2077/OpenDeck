use super::{GenericInstancePayload, send_to_plugin, send_to_property_inspector};

use crate::shared::ActionContext;

use serde::Serialize;

#[derive(Serialize)]
struct DidReceiveSettingsEvent {
	event: &'static str,
	action: String,
	context: ActionContext,
	device: String,
	payload: GenericInstancePayload,
}

pub async fn did_receive_settings(instance: &crate::shared::ActionInstance, to_property_inspector: bool) -> Result<(), anyhow::Error> {
	let data = DidReceiveSettingsEvent {
		event: "didReceiveSettings",
		action: instance.action.uuid.clone(),
		context: instance.context.clone(),
		device: instance.context.device.clone(),
		payload: GenericInstancePayload::new(instance),
	};
	if to_property_inspector {
		send_to_property_inspector(&instance.context, &data).await
	} else {
		send_to_plugin(&instance.action.plugin, &data).await
	}
}

#[derive(Serialize)]
struct DidReceiveGlobalSettingsPayload {
	settings: serde_json::Value,
}

#[derive(Serialize)]
struct DidReceiveGlobalSettingsEvent {
	event: &'static str,
	payload: DidReceiveGlobalSettingsPayload,
}

pub async fn did_receive_global_settings(context: &str, to_property_inspector: bool) -> Result<(), anyhow::Error> {
	let settings = crate::store::get_global_settings(context);

	let data = DidReceiveGlobalSettingsEvent {
		event: "didReceiveGlobalSettings",
		payload: DidReceiveGlobalSettingsPayload { settings },
	};

	if to_property_inspector {
		let profile_stores = crate::store::profiles::PROFILE_STORES.read().await;
		for context in profile_stores.all_from_plugin(context) {
			send_to_property_inspector(&context, &data).await?;
		}
	} else {
		send_to_plugin(context, &data).await?;
	}

	Ok(())
}

pub async fn show_settings_interface(plugin: &str) -> Result<(), anyhow::Error> {
	send_to_plugin(plugin, &serde_json::json!({ "event": "showSettingsInterface" })).await
}
