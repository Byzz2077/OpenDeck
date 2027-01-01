import type { Release } from "./pluginUpdates.ts";

/** The browser's own fetch, as the global one is replaced with one that is sent by the backend. */
// deno-lint-ignore no-explicit-any
export const fetchNative: typeof fetch = (globalThis as any).fetchNative ?? globalThis.fetch;

/** The owner and name of a repository, such as "nekename/OpenDeck". */
export function repositoryName(url: string): string {
	return new URL(url).pathname.split("/").slice(1, 3).join("/");
}

async function request<T>(repository: string, path: string): Promise<T> {
	const response = await fetchNative(`https://api.github.com/repos/${repositoryName(repository)}/${path}`);
	if (!response.ok) throw new Error(`GitHub: ${response.status} ${response.statusText}`.trim());
	return response.json();
}

/** The releases of a repository, with the latest one first. */
export const fetchReleases = (repository: string) => request<Release[]>(repository, "releases");
export const fetchLatestRelease = (repository: string) => request<Release>(repository, "releases/latest");
