import type { ActionInstance } from "./ActionInstance.ts";
import type { Context } from "./Context.ts";
import type { DeviceInfo } from "./DeviceInfo.ts";
import type { Profile } from "./Profile.ts";

import { linkedProfile } from "./profileLinks.ts";
import { type PagedProfile, profileName, siblingNumber } from "./profileNames.ts";
import { inspectedInstance } from "./propertyInspector.ts";

import { type Writable, writable } from "svelte/store";

/** What the panel shows below the selected key: the settings of its action, how it looks, or the actions it can be changed to. */
export type KeyPanelMode = "settings" | "text" | "picture" | "change";
export const keyPanelMode: Writable<KeyPanelMode> = writable("settings");
inspectedInstance.subscribe(() => keyPanelMode.set("settings"));

export const LOOK_TARGET = "key-panel-look";

/** Name of the category that each action is listed in, by the UUID of the action. */
export const actionCategories: Writable<{ [uuid: string]: string }> = writable({});

/** Splits an action context such as "device.profile.Keypad.0.0" into the slot it belongs to and its index in that slot. */
export function parseContext(inspected: string | Context): { context: Context; index: number } {
	if (typeof inspected != "string") return { context: inspected, index: 0 };
	const parts = inspected.split(".");
	const [controller, position, index] = parts.slice(-3);
	const [device, ...profile] = parts.slice(0, -3);
	return { context: { device, profile: profile.join("."), controller, position: parseInt(position) }, index: parseInt(index) };
}

export function isSameSlot(a: Context, b: Context): boolean {
	return a.device == b.device && a.profile == b.profile && a.controller == b.controller && a.position == b.position;
}

/** The name of a slot, such as "Key 3". */
export function describeSlot({ controller, position }: Context, device: DeviceInfo, t: (key: string) => string): string {
	if (controller == "Encoder") return `${t("device_view.encoder")} ${position + 1}`;
	if (controller == "Infobar") return t("device_view.infobar");
	const keys = device.rows * device.columns;
	return position >= keys ? `${t("device_view.touchpoint")} ${position - keys + 1}` : `${t("device_view.key")} ${position + 1}`;
}

type Translate = (key: string, values?: { [name: string]: string | number }) => string;

/** What is written on a slot without a display, such as a touch point. */
export function describeInstance(instance: ActionInstance, profile: string | undefined, profiles: PagedProfile[], t: Translate): string {
	const state = instance.states[instance.current_state];
	if (state?.text_override) return state.text_override;
	const target = linkedProfile(instance.settings);
	if (!target) return state?.text || instance.action.name;
	const n = siblingNumber(target, profile, profiles);
	return n ? t("pages.n", { n }) : profileName(target, profiles);
}

export function slotsOf(profile: Profile, controller: string): (ActionInstance | null)[] {
	return controller == "Encoder" ? profile.sliders : controller == "Infobar" ? profile.infobars : profile.keys;
}
