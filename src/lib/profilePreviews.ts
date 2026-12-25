import type { Profile } from "./Profile.ts";

import { invoke } from "@tauri-apps/api/core";
import { type Writable, writable } from "svelte/store";

type ProfilePreviews = { [device: string]: { [profile: string]: Profile } };

/** Contents of every profile, for display only. The selected profile is kept up to date as it is edited. */
export const profilePreviews: Writable<ProfilePreviews> = writable({});

/** Reads profiles from the backend, which also has changes that plugins made while a profile was selected. */
export async function loadPreviews(device: string, ids: string[]) {
	const loaded = await Promise.all(
		ids.map(async (id) => {
			try {
				return [id, await invoke<Profile>("get_profile", { device, id })] as const;
			} catch (error) {
				console.error(`Failed to load preview of profile ${id}`, error);
				return null;
			}
		}),
	);
	profilePreviews.update((previews) => ({ ...previews, [device]: { ...previews[device], ...Object.fromEntries(loaded.filter((entry) => entry != null)) } }));
}

export function updatePreview(device: string, profile: Profile) {
	profilePreviews.update((previews) => ({ ...previews, [device]: { ...previews[device], [profile.id]: profile } }));
}
