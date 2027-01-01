import { chooseColour, chosenColours } from "./profileColours.ts";
import type { PagedProfile } from "./profileNames.ts";
import { loadPreviews } from "./profilePreviews.ts";

import { invoke } from "@tauri-apps/api/core";
import { get, type Writable, writable } from "svelte/store";

/** The profiles of each device, with their pages. */
export const profileLists: Writable<{ [device: string]: PagedProfile[] }> = writable({});

export async function loadProfiles(device: string): Promise<PagedProfile[]> {
	const profiles = await invoke<PagedProfile[]>("get_profiles", { device });
	profileLists.update((all) => ({ ...all, [device]: profiles }));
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
	| { type: "delete"; pages: string[] }
	| { type: "add_page"; id: string }
	| { type: "name_page"; id: string; title: string }
	| { type: "sort_pages"; pages: string[] }
	| { type: "connect"; id: string; other: string }
	| { type: "disconnect"; id: string };

let queue: Promise<unknown> = Promise.resolve();

/** Returns the ID of the page that was added. Changes wait for each other, so that they are made in the order of the clicks. */
export function changeProfiles(device: string, change: ProfileChange): Promise<string | undefined> {
	const result = queue.then(async () => {
		const before = get(profileLists)[device] ?? [];
		const { profiles, created } = await invoke<{ profiles: PagedProfile[]; created: string | null }>("change_profiles", { device, change });

		// The colour belongs to the first page, which can be another one now.
		const colours = get(chosenColours)[device] ?? {};
		for (const { folder, name, pages } of profiles) {
			const original =
				change.type == "duplicate" && pages[0].id == created
					? before.find((other) => other.pages.some(({ id }) => id == change.id))
					: before.find((other) => other.folder == folder && other.name == name);
			const colour = colours[original?.pages[0].id ?? ""];
			if (colour && original?.pages[0].id != pages[0].id) chooseColour(device, pages[0].id, colour);
		}

		profileLists.update((all) => ({ ...all, [device]: profiles }));
		// Keys that open a profile may have been changed as well.
		await loadPreviews(
			device,
			profiles.flatMap(({ pages }) => pages.map(({ id }) => id)),
		);
		return created ?? undefined;
	});
	queue = result.catch(() => {});
	return result;
}
