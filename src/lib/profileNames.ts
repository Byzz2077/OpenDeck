/** Profiles that are connected as pages, in their order. */
export type PageSet = { name: string; pages: string[] };

/** A page is shown with its number, which starts at 1. */
export type ProfilePage = { id: string; name: string; number: number };
/** A set of pages, or a profile that is not connected to others. */
export type ProfileGroup = { name: string; pages: ProfilePage[] };
export type ProfileSection = { folder: string; groups: ProfileGroup[] };

function split(id: string): { folder: string; name: string } {
	const index = id.indexOf("/");
	return index == -1 ? { folder: "", name: id } : { folder: id.slice(0, index), name: id.slice(index + 1) };
}

function tidy(name: string): string {
	const spaced = name.replace(/_/g, " ").trim();
	return spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

/** Whether a profile is used internally, such as for drafts. Users cannot choose names that start like this. */
export function isHiddenProfile(id: string): boolean {
	return id.startsWith("~");
}

/** The readable form of a profile ID. Only for display: the ID itself never changes. */
export function displayName(id: string): string {
	return tidy(split(id).name);
}

/** The number of a page that is linked to from another page of its set. */
export function siblingNumber(target: string, current: string | undefined, sets: PageSet[]): number | undefined {
	const set = sets.find(({ pages }) => pages.includes(target));
	return set && current != undefined && set.pages.includes(current) ? set.pages.indexOf(target) + 1 : undefined;
}

/** Sorts profiles into folders, and gathers connected ones into a single group. It is in the folder of its first page. */
export function groupProfiles(ids: string[], sets: PageSet[]): ProfileSection[] {
	const connected = sets.map(({ name, pages }) => ({ name, pages: pages.filter((id) => ids.includes(id)) })).filter(({ pages }) => pages.length);
	const alone = ids.filter((id) => !connected.some(({ pages }) => pages.includes(id)));

	const sections = new Map<string, ProfileGroup[]>();
	for (const { name, pages } of [...connected, ...alone.map((id) => ({ name: "", pages: [id] }))]) {
		const { folder } = split(pages[0]);
		const group = {
			name: (pages.length > 1 && name) || displayName(pages[0]),
			pages: pages.map((id, index) => ({ id, name: displayName(id), number: index + 1 })),
		};
		sections.set(folder, [...(sections.get(folder) ?? []), group]);
	}

	return [...sections]
		.sort(([a], [b]) => a.localeCompare(b))
		.map(([folder, groups]) => ({
			folder,
			groups: groups.sort((a, b) => (a.pages[0].id == "Default" ? -1 : b.pages[0].id == "Default" ? 1 : a.name.localeCompare(b.name))),
		}));
}

/** A name for a new page that no profile has yet. */
export function newPageId(group: ProfileGroup, ids: string[]): string {
	const { folder } = split(group.pages[0].id);
	// Only these characters can be used in names of profiles.
	const name =
		group.name
			.normalize("NFD")
			.replace(/[^a-zA-Z0-9_ ]/g, "")
			.replace(/\s+/g, " ")
			.trim() || "Page";
	// Files that only differ in upper and lower case are the same on some systems.
	const taken = new Set(ids.map((id) => id.toLowerCase()));
	for (let number = group.pages.length + 1; ; number++) {
		const id = `${folder ? `${folder}/` : ""}${name} ${number}`;
		if (!taken.has(id.toLowerCase())) return id;
	}
}
