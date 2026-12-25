import type { ActionInstance } from "./ActionInstance.ts";
import type { Context } from "./Context.ts";
import type { Profile } from "./Profile.ts";

import { type Writable, writable } from "svelte/store";

export type KeyPanelTab = "settings" | "look" | "add";
export const keyPanelTab: Writable<KeyPanelTab> = writable("add");

export const LOOK_TARGET = "key-panel-look";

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

export function slotsOf(profile: Profile, controller: string): (ActionInstance | null)[] {
	return controller == "Encoder" ? profile.sliders : controller == "Infobar" ? profile.infobars : profile.keys;
}
