/** A profile with its pages in the order of the user. Pages that only have a number have no title. */
export type PagedProfile = { folder: string; name: string; pages: { id: string; title: string }[]; colour?: string | null };

/** A page is shown with its number, which starts at 1. */
export type ProfilePage = { id: string; title: string; number: number };
export type ProfileGroup = { folder: string; name: string; pages: ProfilePage[]; colour?: string | null };
export type ProfileSection = { folder: string; groups: ProfileGroup[] };

/** Whether a profile is used internally, such as for drafts. */
export function isHiddenProfile(id: string): boolean {
	return id.startsWith("~");
}

/** The name with the folder, such as "Work/Mail". */
export function fullName({ folder, name }: { folder: string; name: string }): string {
	return folder ? `${folder}/${name}` : name;
}

/** The readable form of an ID, for profiles that have no name yet. */
function readable(id: string): string {
	const spaced = id
		.slice(id.indexOf("/") + 1)
		.replace(/_/g, " ")
		.trim();
	return spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

export function hasPage(id: string, profiles: PagedProfile[]): boolean {
	return profiles.some(({ pages }) => pages.some((page) => page.id == id));
}

/** What a page is called outside of its profile. The first one stands for the whole profile. */
export function profileName(id: string, profiles: PagedProfile[] = []): string {
	for (const { name, pages } of profiles) {
		const index = pages.findIndex((page) => page.id == id);
		if (index == -1) continue;
		return index == 0 ? name : pages[index].title ? `${name}, ${pages[index].title}` : `${name} ${index + 1}`;
	}
	return readable(id);
}

/** The page that a link leads to. Links can also be written by hand, with the name of a profile. */
export function findPage(target: string, profiles: PagedProfile[]): string | undefined {
	const ids = profiles.flatMap(({ pages }) => pages.map(({ id }) => id));
	if (ids.includes(target)) return target;
	return ids.find((id) => {
		const { folder } = profiles.find(({ pages }) => pages.some((page) => page.id == id))!;
		return fullName({ folder, name: profileName(id, profiles) }) == target;
	});
}

/** The number of a page that is linked to from another page of its profile. */
export function siblingNumber(target: string, current: string | undefined, profiles: PagedProfile[]): number | undefined {
	const pages = profiles.find(({ pages }) => pages.some(({ id }) => id == target))?.pages;
	return pages?.some(({ id }) => id == current) ? pages.findIndex(({ id }) => id == target) + 1 : undefined;
}

/** Sorts profiles into their folders, where they keep their order. */
export function groupProfiles(profiles: PagedProfile[]): ProfileSection[] {
	const sections = new Map<string, ProfileGroup[]>();
	for (const { folder, name, pages, colour } of profiles) {
		const group = { folder, name, colour, pages: pages.map((page, index) => ({ ...page, number: index + 1 })) };
		sections.set(folder, [...(sections.get(folder) ?? []), group]);
	}
	return [...sections].sort(([a], [b]) => a.localeCompare(b)).map(([folder, groups]) => ({ folder, groups }));
}
