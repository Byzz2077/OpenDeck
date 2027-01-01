import type { ProfileGroup } from "./profileNames.ts";

import { type Writable, writable } from "svelte/store";

export type ProfileColour = { stage: string; accent: string };

export const PROFILE_COLOURS: { [name: string]: ProfileColour & { hue: number | null } } = {
	violet: { stage: "#352e52", accent: "#b9a7ff", hue: 253 },
	yellow: { stage: "#4a4312", accent: "#ffd84a", hue: 50 },
	blue: { stage: "#14405f", accent: "#7cc8ff", hue: 205 },
	pink: { stage: "#5a2440", accent: "#ff9ec4", hue: 325 },
	green: { stage: "#17493c", accent: "#7fe0b8", hue: 150 },
	orange: { stage: "#5a3218", accent: "#ffb27a", hue: 24 },
	red: { stage: "#5c2326", accent: "#ff9a94", hue: 0 },
	grey: { stage: "#2c2a31", accent: "#d8d4df", hue: null },
};

// Used in turn for profiles whose icon has no distinct colour.
const FALLBACKS = ["yellow", "green", "blue", "pink", "orange"];

const STORAGE_KEY = "opendeck_profile_colours";

type ChosenColours = { [device: string]: { [profile: string]: string } };

function load(): ChosenColours {
	try {
		return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
	} catch {
		return {};
	}
}

export const chosenColours: Writable<ChosenColours> = writable(load());

export function chooseColour(device: string, profile: string, name: string) {
	chosenColours.update((colours) => {
		const updated = { ...colours, [device]: { ...colours[device], [profile]: name } };
		try {
			localStorage.setItem(STORAGE_KEY, JSON.stringify(updated));
		} catch {}
		return updated;
	});
}

function nearestColour(hue: number): string {
	let nearest = "violet";
	let smallest = Infinity;
	for (const [name, colour] of Object.entries(PROFILE_COLOURS)) {
		if (colour.hue == null) continue;
		const distance = Math.abs(((hue - colour.hue + 540) % 360) - 180);
		if (distance < smallest) [nearest, smallest] = [name, distance];
	}
	return nearest;
}

/** The hue that covers most of an image, or null if the image is mostly black, white or grey. */
async function dominantHue(source: string): Promise<number | null> {
	const SIZE = 24;
	const image = new Image();
	image.crossOrigin = "anonymous";
	image.src = source;
	await image.decode();

	const canvas = document.createElement("canvas");
	canvas.width = canvas.height = SIZE;
	const context = canvas.getContext("2d");
	if (!context) return null;
	context.drawImage(image, 0, 0, SIZE, SIZE);
	const { data } = context.getImageData(0, 0, SIZE, SIZE);

	const buckets: number[] = Array(12).fill(0);
	for (let i = 0; i < data.length; i += 4) {
		const [r, g, b] = [data[i] / 255, data[i + 1] / 255, data[i + 2] / 255];
		const max = Math.max(r, g, b);
		const chroma = max - Math.min(r, g, b);
		if (chroma < 0.15 || data[i + 3] < 128) continue;
		const sector = max == r ? ((g - b) / chroma) % 6 : max == g ? (b - r) / chroma + 2 : (r - g) / chroma + 4;
		buckets[Math.floor((((sector * 60 + 360) % 360) + 15) / 30) % 12] += chroma;
	}

	const strongest = Math.max(...buckets);
	return strongest < SIZE * SIZE * 0.04 ? null : buckets.indexOf(strongest) * 30;
}

/** Picks a colour for a profile from its icon. `index` keeps neighbouring profiles without a distinct colour apart. */
async function automaticColour(profile: string, icon: string | undefined, index: number): Promise<string> {
	if (profile == "Default") return "violet";
	if (icon) {
		try {
			const hue = await dominantHue(icon);
			if (hue != null) return nearestColour(hue);
		} catch {}
	}
	return FALLBACKS[index % FALLBACKS.length];
}

/** Names of the colours of every group of profiles, by the ID of its first page. */
export type GroupColours = { [profile: string]: string };

export async function automaticColours(unsorted: ProfileGroup[], icons: { [profile: string]: string }): Promise<GroupColours> {
	// The order of the IDs stays the same when profiles are renamed and their pages are sorted, so the colours do as well.
	const firstId = ({ pages }: ProfileGroup) => pages.map(({ id }) => id).sort()[0];
	const keys = new Map(unsorted.map((group) => [group, firstId(group)]));
	const groups = unsorted.toSorted((a, b) => Number(keys.get(b) == "Default") - Number(keys.get(a) == "Default") || keys.get(a)!.localeCompare(keys.get(b)!));
	const names = await Promise.all(
		groups.map((group, index) => {
			const icon = group.pages.map(({ id }) => icons[id]).find((image) => image);
			return automaticColour(keys.get(group)!, icon, Math.max(index - 1, 0));
		}),
	);
	return Object.fromEntries(groups.map((group, index) => [group.pages[0].id, names[index]]));
}

export function groupColour(colours: GroupColours, group: ProfileGroup | undefined): ProfileColour {
	return PROFILE_COLOURS[colours[group?.pages[0].id ?? ""]] ?? PROFILE_COLOURS.violet;
}
