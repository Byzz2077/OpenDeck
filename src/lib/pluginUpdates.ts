/** What is needed to install a plugin from its releases on GitHub. */
export type GitHubPlugin = {
	name: string;
	author: string;
	repository: string;
	description?: string;
	download_url: string | undefined;
	flags?: {
		ai_assisted?: boolean;
	};
};

type Installed = { name: string; author?: string; version: string; url?: string | null; builtin: boolean };
type Release = { tag_name: string; assets?: { name: string }[] };

/** Where an installed plugin that is not in the open-source list comes from, if its manifest links to a repository on GitHub. */
export function detailsFromManifest({ name, author, url, builtin }: Installed): GitHubPlugin | undefined {
	const [, repository] = /^(https:\/\/github\.com\/[\w-]+\/[\w.-]+?)(?:\.git)?(?:[/?#].*)?$/i.exec(url?.trim() ?? "") ?? [];
	if (!repository || builtin) return undefined;
	return { name, author: author ?? "", repository, download_url: undefined };
}

function parseVersion(version: string): number[] | undefined {
	return /^v?\d+(\.\d+){0,3}$/i.test(version) ? version.replace(/^v/i, "").split(".").map(Number) : undefined;
}

/**
 * The version of a release, if an installed plugin that is not in the open-source list can be updated to it. Nobody has checked how
 * such a plugin names its releases, or whether they contain it at all, so this is stricter than for the others.
 */
export function newerVersion(release: Release, installed: Installed): string | false {
	const [current, latest] = [parseVersion(installed.version), parseVersion(release.tag_name)];
	if (!current || !latest || !release.assets?.some(({ name }) => name.toLowerCase().endsWith(".streamdeckplugin"))) return false;
	for (let i = 0; i < 4; i++) {
		const difference = (latest[i] ?? 0) - (current[i] ?? 0);
		if (difference) return difference > 0 && latest.join(".");
	}
	return false;
}
