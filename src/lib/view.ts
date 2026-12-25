import { type Writable, writable } from "svelte/store";

export type View = "deck" | "overview" | "discover";
export const view: Writable<View> = writable("deck");

const STORAGE_KEY = "opendeck_deck_scale";
export const MIN_DECK_SCALE = 0.5;
export const MAX_DECK_SCALE = 1;

function loadScale(): number {
	try {
		const stored = parseFloat(localStorage.getItem(STORAGE_KEY) ?? "");
		if (stored >= MIN_DECK_SCALE && stored <= MAX_DECK_SCALE) return stored;
	} catch {}
	return 0.75;
}

/** Size of the deck, as a fraction of the space that is available for it. */
export const deckScale: Writable<number> = writable(loadScale());
deckScale.subscribe((value) => {
	try {
		localStorage.setItem(STORAGE_KEY, value.toString());
	} catch {}
});

export function resizeDeck(delta: number) {
	deckScale.update((value) => Math.min(MAX_DECK_SCALE, Math.max(MIN_DECK_SCALE, Math.round((value + delta) * 100) / 100)));
}
