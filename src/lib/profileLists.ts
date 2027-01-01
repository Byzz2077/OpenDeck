import { t } from "./i18n.ts";
import type { PagedProfile } from "./profileNames.ts";
import { loadPreviews } from "./profilePreviews.ts";

import { invoke } from "@tauri-apps/api/core";
import { message } from "@tauri-apps/plugin-dialog";
import { get, type Writable, writable } from "svelte/store";

/** The profiles of each device, with their pages. */
export const profileLists: Writable<{ [device: string]: PagedProfile[] }> = writable({});

function setProfiles(device: string, profiles: PagedProfile[]) {
	profileLists.update((all) => ({ ...all, [device]: profiles }));
	return loadPreviews(
		device,
		profiles.flatMap(({ pages }) => pages.map(({ id }) => id)),
	);
}

export async function loadProfiles(device: string): Promise<PagedProfile[]> {
	const profiles = await invoke<PagedProfile[]>("get_profiles", { device });
	setProfiles(device, profiles);
	return profiles;
}

/** The profile to open when another one is not there any more. */
export function otherProfile(profiles: PagedProfile[], without: string[] = []): string | undefined {
	const ids = profiles.map(({ pages }) => pages.find(({ id }) => !without.includes(id))?.id).filter((id) => id != undefined);
	return ids.find((id) => id == "Default") ?? ids[0];
}

/** Profiles are given by the ID of any of their pages. */
export type ProfileChange =
	| { type: "create"; name: string }
	| { type: "duplicate"; id: string; name: string }
	| { type: "rename"; id: string; name: string }
	| { type: "set_colour"; id: string; colour: string }
	| { type: "delete"; pages: string[] }
	| { type: "add_page"; id: string }
	| { type: "name_page"; id: string; title: string }
	| { type: "sort_pages"; pages: string[] }
	| { type: "sort_profiles"; profiles: string[] }
	| { type: "connect"; id: string; other: string }
	| { type: "disconnect"; id: string };

let queue: Promise<unknown> = Promise.resolve();

/**
 * Changes the profiles of a device, and tells the user if that is not possible. Returns the ID of the page that was added.
 *
 * Changes wait for each other, so that they are made in the order of the clicks.
 */
export function changeProfiles(device: string, change: ProfileChange): Promise<string | undefined> {
	const result = queue.then(async () => {
		try {
			const { profiles, created } = await invoke<{ profiles: PagedProfile[]; created: string | null }>("change_profiles", { device, change });
			// Keys that open a profile may have been changed as well.
			await setProfiles(device, profiles);
			return created ?? undefined;
		} catch (error: any) {
			message(String(error?.message ?? error), { title: get(t)("profile_manager.failed"), buttons: { ok: get(t)("dialog.ok") } });
		}
	});
	queue = result;
	return result;
}

/** Earlier versions kept the colours of profiles in the window. */
export async function takeOverColours(device: string) {
	const STORAGE_KEY = "opendeck_profile_colours";
	const { [device]: colours, ...others } = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
	if (!colours) return;
	for (const { colour, pages } of get(profileLists)[device] ?? []) {
		const old = colours[pages[0].id];
		if (old && !colour) await changeProfiles(device, { type: "set_colour", id: pages[0].id, colour: old });
	}
	localStorage.setItem(STORAGE_KEY, JSON.stringify(others));
}
