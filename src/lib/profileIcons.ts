import type { Profile } from "./Profile.ts";

import { type Writable, writable } from "svelte/store";

const STORAGE_KEY = "opendeck_profile_icons";

type ProfileIcons = { [device: string]: { [profile: string]: string } };

function load(): ProfileIcons {
	try {
		return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
	} catch {
		return {};
	}
}

/** Images for profiles, taken from the keys that open them. */
export const profileIcons: Writable<ProfileIcons> = writable(load());

/** The profile that a "switch profile" action opens, for the built-in action and for Hold Switch. */
export function linkedProfile(settings: any): string | undefined {
	const target = settings?.tap ?? settings?.profile;
	return typeof target == "string" && target ? target : undefined;
}

/** Remembers the custom image of every key in this profile that opens another one. */
export function rememberIcons(profile: Profile) {
	const found: { [profile: string]: string } = {};
	for (const key of profile.keys) {
		const target = linkedProfile(key?.settings);
		const image = key?.states[key.current_state]?.image_override;
		if (target && image) found[target] = image;
	}

	profileIcons.update((icons) => {
		const known = icons[profile.device] ?? {};
		if (Object.entries(found).every(([target, image]) => known[target] == image)) return icons;
		const updated = { ...icons, [profile.device]: { ...known, ...found } };
		try {
			localStorage.setItem(STORAGE_KEY, JSON.stringify(updated));
		} catch {}
		return updated;
	});
}
