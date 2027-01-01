import type { Context } from "./Context.ts";
import type { Profile } from "./Profile.ts";

import { loadProfiles, takeOverColours } from "./profileLists.ts";
import { loadPreviews } from "./profilePreviews.ts";
import { inspectedInstance, inspectedParentAction, profileRevision } from "./propertyInspector.ts";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { derived, get, type Writable, writable } from "svelte/store";

/** The profile that is open on each device. Its keys are edited in place. */
export const openProfiles: Writable<{ [device: string]: Profile }> = writable({});

/** Profiles that were asked for, but are not loaded yet. */
const requested: Writable<{ [device: string]: string }> = writable({});

/** The ID of the profile that is open on each device, or about to be. */
export const openIds = derived([openProfiles, requested], ([$openProfiles, $requested]): { [device: string]: string } => ({
	...Object.fromEntries(Object.entries($openProfiles).map(([device, { id }]) => [device, id])),
	...$requested,
}));

const queues: { [device: string]: Promise<unknown> } = {};

/** Requests for a device wait for each other, as the answers could arrive in another order otherwise. */
function enqueue(device: string, request: () => Promise<void>): Promise<void> {
	const result = (queues[device] ?? Promise.resolve()).then(request);
	queues[device] = result.catch(() => {});
	return result;
}

async function readOpenProfile(device: string) {
	const profile = await invoke<Profile>("get_selected_profile", { device });
	openProfiles.update((all) => ({ ...all, [device]: profile }));
}

async function switchProfile(device: string, id: string) {
	const previous = get(openProfiles)[device]?.id;
	await invoke("set_selected_profile", { device, id });
	if (previous != id) stopEditing(device);
	await readOpenProfile(device);
	// Plugins may have changed it since it was opened.
	if (previous && previous != id) loadPreviews(device, [previous]);
}

/** What is being edited belongs to a profile, so it has to be closed along with that. */
function stopEditing(device: string) {
	const isOnDevice = (edited: string | Context | null) => (typeof edited == "string" ? edited.startsWith(`${device}.`) : edited?.device == device);
	if (isOnDevice(get(inspectedInstance))) inspectedInstance.set(null);
	if (isOnDevice(get(inspectedParentAction))) inspectedParentAction.set(null);
}

/** Opens a profile on a device, and waits until it has been loaded or another one was asked for. */
export async function openProfile(device: string, id: string): Promise<void> {
	if (get(openIds)[device] == id) return;
	requested.update((all) => ({ ...all, [device]: id }));
	try {
		// Only the latest request matters.
		await enqueue(device, async () => {
			if (get(requested)[device] == id) await switchProfile(device, id);
		});
	} catch (error) {
		console.error(`Failed to open profile ${id}`, error);
	} finally {
		requested.update(({ [device]: latest, ...others }) => (latest && latest != id ? { ...others, [device]: latest } : others));
	}
}

/** Loads everything that is shown about a device that was connected, and lets its plugins draw the keys. */
export async function startDevice(device: string) {
	// The keys come first, as loading all profiles takes longer the more there are.
	await enqueue(device, async () => {
		const { id } = await invoke<Profile>("get_selected_profile", { device });
		await switchProfile(device, id);
	});
	await loadProfiles(device);
	await takeOverColours(device);
}

const openDevices = () => Object.keys(get(openProfiles));

listen("rerender_images", () => openDevices().forEach((device) => enqueue(device, () => readOpenProfile(device))));

listen("switch_profile", ({ payload }: { payload: { device: string; profile: string } }) => openProfile(payload.device, payload.profile));

// Keys were replaced outside of the window.
listen("profiles_changed", async () => {
	await Promise.all(
		openDevices().map(async (device) => {
			stopEditing(device);
			await loadProfiles(device);
			await enqueue(device, () => readOpenProfile(device));
		}),
	);
	profileRevision.update((revision) => revision + 1);
});
