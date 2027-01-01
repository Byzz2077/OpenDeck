import type { GitHubPlugin } from "./pluginUpdates.ts";

import { fetchNative } from "./github.ts";

import { type Readable, writable } from "svelte/store";

export type ArchivePlugin = { id: string; name: string; author: string };

type State<T> = { status: "idle" | "loading" | "failed"; value?: undefined } | { status: "loaded"; value: T };
type RemoteList<T> = Readable<State<T>> & {
	/** Loads the list, unless that was already done. Tries again if it has failed before. */
	load: () => Promise<T | undefined>;
};

function remoteList<T>(url: string): RemoteList<T> {
	const { subscribe, set } = writable<State<T>>({ status: "idle" });
	let loading: Promise<T | undefined> | undefined;

	async function request(): Promise<T | undefined> {
		set({ status: "loading" });
		try {
			const response = await fetchNative(url);
			if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
			const value: T = await response.json();
			set({ status: "loaded", value });
			return value;
		} catch (error) {
			console.error(`Failed to load ${url}`, error);
			loading = undefined;
			set({ status: "failed" });
		}
	}

	return { subscribe, load: () => (loading ??= request()) };
}

/** The list of open-source plugins, by their short IDs. */
export const catalogue = remoteList<{ [id: string]: GitHubPlugin }>("https://openactionapi.github.io/plugins/catalogue.json");

/** Plugins that were in the store of the Elgato app. */
export const archive = remoteList<ArchivePlugin[]>("https://plugins.amankhanna.me/catalogue.json");
