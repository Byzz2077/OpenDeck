import type { Profile } from "./Profile.ts";

import { linkedProfile } from "./profileLinks.ts";
import { getImage } from "./rendererHelper.ts";

/** Icons for profiles, taken from the custom images of keys that open them. */
export function findProfileIcons(profiles: { [id: string]: Profile } | undefined): { [profile: string]: string } {
	const icons: { [profile: string]: string } = {};
	for (const profile of Object.values(profiles ?? {})) {
		for (const key of profile.keys) {
			const target = linkedProfile(key?.settings);
			const image = key?.states[key.current_state]?.image_override;
			if (target && image) icons[target] ??= getImage(image, undefined);
		}
	}
	return icons;
}
