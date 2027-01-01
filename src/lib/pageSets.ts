import type { PageSet, ProfileGroup } from "./profileNames.ts";

import { loadPreviews } from "./profilePreviews.ts";

import { invoke } from "@tauri-apps/api/core";
import { get, type Writable, writable } from "svelte/store";

/** Profiles that are connected as pages, by device. */
export const pageSets: Writable<{ [device: string]: PageSet[] }> = writable({});

export async function loadPageSets(device: string) {
	const sets = await invoke<PageSet[]>("get_page_sets", { device });
	pageSets.update((all) => ({ ...all, [device]: sets }));
}

/** Changes the pages of a group, which can take pages from others. With a single page, it is not a set any more. */
export async function savePages(device: string, group: ProfileGroup, name: string, pages: string[]) {
	const own = new Set([...group.pages.map(({ id }) => id), ...pages]);
	const others = (get(pageSets)[device] ?? []).map((set) => ({ ...set, pages: set.pages.filter((id) => !own.has(id)) }));
	const sets = await invoke<PageSet[]>("set_page_sets", { device, sets: [...others, { name, pages }] });
	pageSets.update((all) => ({ ...all, [device]: sets }));

	// Pages can be opened on the device right away. If its touch points were cleared later, they stay like that.
	const isNew = group.pages.length == 1;
	const added = pages.length > 1 ? pages.filter((id) => isNew || !group.pages.some((page) => page.id == id)) : [];
	if (added.length) {
		await invoke("add_page_buttons", { device, profiles: added });
		await loadPreviews(device, added);
	}
}
