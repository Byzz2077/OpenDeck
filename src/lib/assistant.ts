import type { ActionInstance } from "./ActionInstance.ts";
import type { Context } from "./Context.ts";
import type { Profile } from "./Profile.ts";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type Writable, writable } from "svelte/store";
import { slotsOf } from "./keyPanel.ts";

export type DraftProfile = {
	/** The profile that the changes are for. */
	target: string;
	/** The profile that holds the changes. It can be opened like any other. */
	id: string;
	new: boolean;
	/** Slots that were taken over when the draft was accepted. */
	accepted: string[];
};

export type Draft = {
	id: number;
	title: string;
	summary: string;
	client: string;
	device: string;
	status: "working" | "ready" | "accepted" | "denied";
	automatic: boolean;
	feedback: string | null;
	updated: number;
	profiles: DraftProfile[];
	plugins: { id: string; name: string; reason: string }[];
};

/** A slot that a draft changes, such as "Keypad.3". */
export type DraftChange = { target: string; slot: string; conflict: boolean };

export type Assistant = { drafts: Draft[]; last_used: [client: string, time: number] | null };

export type AssistantSetup = { command: string; args: string[]; claude_installed: boolean; claude_connected: boolean };

export const assistant: Writable<Assistant> = writable({ drafts: [], last_used: null });
listen("assistant_changed", ({ payload }: { payload: Assistant }) => assistant.set(payload));
invoke<Assistant | null>("get_assistant").then((value) => value && assistant.set(value));

export function isOpen(draft: Draft): boolean {
	return draft.status == "working" || draft.status == "ready";
}

/** The draft that a profile belongs to. */
export function findDraft({ drafts }: Assistant, profile: string | undefined): { draft: Draft; profile: DraftProfile } | undefined {
	for (const draft of drafts) {
		const found = draft.profiles.find(({ id }) => id == profile);
		if (found) return { draft, profile: found };
	}
}

export function parseSlot(slot: string): Pick<Context, "controller" | "position"> {
	const [controller, position] = slot.split(".");
	return { controller, position: parseInt(position) };
}

export function instanceIn(profile: Profile | undefined, slot: string): ActionInstance | null {
	const { controller, position } = parseSlot(slot);
	return (profile && slotsOf(profile, controller)[position]) ?? null;
}
