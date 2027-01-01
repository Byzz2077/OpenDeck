import { persisted } from "./persisted.ts";

import { type Writable, writable } from "svelte/store";

export type View = "deck" | "overview" | "discover" | "assistant";
export const view: Writable<View> = writable("deck");

/** The draft that is shown in the Assistant, or the most recent one. */
export const selectedDraft: Writable<number | null> = writable(null);

/** Searches for something in Discover once it is shown. */
export const discoverQuery: Writable<string> = writable("");

export const MIN_DECK_SCALE = 0.5;
export const MAX_DECK_SCALE = 1;

function parseScale(stored: string): number | null {
	const scale = parseFloat(stored);
	return scale >= MIN_DECK_SCALE && scale <= MAX_DECK_SCALE ? scale : null;
}

/** Size of the deck, as a fraction of the space that is available for it. */
export const deckScale = persisted("opendeck_deck_scale", 0.75, parseScale);

export function resizeDeck(delta: number) {
	deckScale.update((value) => Math.min(MAX_DECK_SCALE, Math.max(MIN_DECK_SCALE, Math.round((value + delta) * 100) / 100)));
}
