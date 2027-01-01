import type { Action } from "./Action.ts";
import type { Context } from "./Context.ts";

import { invoke } from "@tauri-apps/api/core";
import { type Writable, writable } from "svelte/store";

/** The instance that is selected, or the slot if there is none in it. */
export const inspectedInstance: Writable<string | Context | null> = writable(null);

let shown: string | null = null;
inspectedInstance.subscribe((value) => {
	const previous = shown;
	shown = typeof value == "string" ? value : null;
	invoke("switch_property_inspector", { old: previous, new: shown });
});

/** Changes when instances were replaced from outside of the UI, so that property inspectors are loaded again. */
export const profileRevision: Writable<number> = writable(0);

export const inspectedParentAction: Writable<Context | null> = writable(null);

export const openContextMenu: Writable<{ context: Context; x: number; y: number } | null> = writable(null);
document.addEventListener("click", () => openContextMenu.set(null));
document.addEventListener("keydown", (event) => {
	if (event.key == "Escape") openContextMenu.set(null);
});
globalThis.addEventListener("blur", () => openContextMenu.set(null));

export type CopiedItem = { type: "instance"; source: Context } | { type: "action"; action: Action };
export const copiedItem: Writable<CopiedItem | null> = writable(null);
