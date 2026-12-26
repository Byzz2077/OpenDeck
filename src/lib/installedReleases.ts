import { type Writable, writable } from "svelte/store";

const STORAGE_KEY = "opendeck_installed_releases";

/** The release a plugin was installed from, and the version in its manifest at that time. */
type InstalledReleases = { [plugin: string]: { tag: string; version: string } };

function load(): InstalledReleases {
	try {
		return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
	} catch {
		return {};
	}
}

/**
 * Some releases still have the version of an earlier one in their manifest, which would make them look outdated right after
 * installing them. Remembering the release makes it possible to tell that they are up to date.
 */
export const installedReleases: Writable<InstalledReleases> = writable(load());
installedReleases.subscribe((value) => {
	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
	} catch {}
});

export function rememberRelease(plugin: string, tag: string, version: string) {
	installedReleases.update((releases) => ({ ...releases, [plugin]: { tag, version } }));
}

/** The release tag of an installed plugin, unless it has been replaced with another version since. */
export function installedTag(releases: InstalledReleases, plugin: { id: string; version: string }): string | undefined {
	const release = releases[plugin.id];
	return release?.version == plugin.version ? release.tag : undefined;
}
