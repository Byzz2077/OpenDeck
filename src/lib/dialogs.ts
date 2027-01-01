import { t } from "./i18n.ts";

import { ask, message } from "@tauri-apps/plugin-dialog";
import { get } from "svelte/store";

export function showMessage(title: string, text: string) {
	return message(text, { title, buttons: { ok: get(t)("dialog.ok") } });
}

/** Shows what went wrong. Commands of the backend fail with a text, and everything else with an error. */
export function showError(title: string, error: unknown) {
	console.error(title, error);
	return showMessage(title, error instanceof Error ? error.message : String(error));
}

export function confirm(title: string, question: string): Promise<boolean> {
	return ask(question, { title, okLabel: get(t)("dialog.yes"), cancelLabel: get(t)("dialog.no") });
}
