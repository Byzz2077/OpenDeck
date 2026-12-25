export type ProfilePage = { id: string; label: string; number: number };
export type ProfileGroup = { name: string; pages: ProfilePage[] };
export type ProfileSection = { folder: string; groups: ProfileGroup[] };

// Matches profiles that are pages of one set, such as "Streaming Page 1" or "Video_Editing_Page_2".
const PAGE_PATTERN = /^(.+?)[\s_]+(page|seite)[\s_]*(\d+)$/i;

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

/** The shortest clear name for a profile that is linked to from another one: "Page 2" within a set, otherwise its full name. */
export function linkName(target: string, current: string | undefined): string {
	const page = split(target).name.match(PAGE_PATTERN);
	const from = current ? split(current).name.match(PAGE_PATTERN) : null;
	if (page && from && split(target).folder == split(current!).folder && tidy(page[1]) == tidy(from[1])) return `${tidy(page[2])} ${page[3]}`;
	return displayName(target);
}

/** Sorts profiles into folders, and gathers profiles that are pages of one set into a single group. */
export function groupProfiles(ids: string[]): ProfileSection[] {
	const sections = new Map<string, Map<string, { id: string; page: number; word: string }[]>>();
	for (const id of ids) {
		const { folder, name } = split(id);
		const match = name.match(PAGE_PATTERN);
		const key = tidy(match ? match[1] : name);
		const groups = sections.get(folder) ?? new Map();
		sections.set(folder, groups);
		groups.set(key, [...(groups.get(key) ?? []), { id, page: match ? parseInt(match[3]) : 0, word: match ? tidy(match[2]) : "" }]);
	}

	return [...sections]
		.sort(([a], [b]) => a.localeCompare(b))
		.map(([folder, groups]) => ({
			folder,
			groups: [...groups]
				.map(([key, entries]) => ({
					name: entries.length == 1 ? displayName(entries[0].id) : key,
					pages: entries.sort((a, b) => a.page - b.page).map(({ id, page, word }) => ({ id, label: page ? `${word} ${page}` : key, number: page })),
				}))
				.sort((a, b) => (a.pages[0].id == "Default" ? -1 : b.pages[0].id == "Default" ? 1 : a.name.localeCompare(b.name))),
		}));
}
