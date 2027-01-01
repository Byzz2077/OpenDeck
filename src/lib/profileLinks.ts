import type { ActionInstance } from "./ActionInstance.ts";
import type { Profile } from "./Profile.ts";
import { findPage, type PagedProfile, type ProfileGroup } from "./profileNames.ts";

/** A key or dial that opens a profile. */
export type ProfileLink = { from: string; to: string; controller: string; position: number };

/** A group of profiles, the key that opens it, and the groups that are opened from there. */
export type ProfileBranch = { group: ProfileGroup; link: ProfileLink; branches: ProfileBranch[] };

/** The built-in "switch profile" action. */
export const PROFILE_SWITCH = "com.amansprojects.starterpack.switchprofile";

/** The built-in actions for pages. They can open a profile when held. */
export const PREVIOUS_PAGE = "com.amansprojects.starterpack.previouspage";
export const NEXT_PAGE = "com.amansprojects.starterpack.nextpage";

/** The profile that a "switch profile" action opens, for the built-in action and for Hold Switch. */
export function linkedProfile(settings: any): string | undefined {
	const target = settings?.tap ?? settings?.profile;
	return typeof target == "string" && target ? target : undefined;
}

/** Every profile of a device that an instance opens, including by the steps of a multi action. */
function findTargets({ settings, children }: ActionInstance, controller: string, device: string, isStep = false): string[] {
	// The built-in action can also switch the profile of another device.
	const isOther = typeof settings?.device == "string" && settings.device && settings.device != device;
	// Steps are only ever tapped.
	const gestures = isStep ? [] : controller == "Encoder" ? [settings?.anticlockwise, settings?.clockwise] : [settings?.hold];
	const own = isOther ? [] : [linkedProfile(settings), ...gestures].filter((target) => typeof target == "string" && target);
	return [...own, ...(children ?? []).flatMap((child) => findTargets(child, controller, device, true))];
}

/** Whether an instance of the built-in action is set to open a profile that does not exist, such as one that was deleted. */
export function hasMissingProfile(instance: ActionInstance, device: string, lists: { [device: string]: PagedProfile[] }): boolean {
	const { action, settings, children } = instance;
	const profiles = lists[settings?.device || device];
	const isPageButton = action.uuid == PREVIOUS_PAGE || action.uuid == NEXT_PAGE;
	const targets =
		action.uuid == PROFILE_SWITCH
			? [settings?.profile ?? "Default", settings?.hold, settings?.anticlockwise, settings?.clockwise]
			: isPageButton
				? [settings?.hold]
				: [];
	return (
		targets.some((target) => target && profiles && !findPage(target, profiles)) || (children ?? []).some((child) => hasMissingProfile(child, device, lists))
	);
}

/** All links between the profiles of a device. */
export function findLinks(profiles: { [id: string]: Profile }): ProfileLink[] {
	return Object.values(profiles).flatMap(({ id, device, keys, sliders }) =>
		Object.entries({ Keypad: keys, Encoder: sliders }).flatMap(([controller, slots]) =>
			slots.flatMap((instance, position) => {
				const targets = new Set(instance ? findTargets(instance, controller, device) : []);
				return [...targets].filter((to) => to != id && profiles[to]).map((to) => ({ from: id, to, controller, position }));
			}),
		),
	);
}

/**
 * Arranges groups of profiles by how they are opened, starting at one of them. Each group is only there once, where it takes the fewest presses to get to.
 * Groups that cannot be opened from there are returned separately.
 */
export function arrangeGroups(root: ProfileGroup, groups: ProfileGroup[], links: ProfileLink[]): { branches: ProfileBranch[]; unlinked: ProfileGroup[] } {
	const groupOf = new Map(groups.flatMap((group) => group.pages.map(({ id }) => [id, group] as const)));
	const branchesOf = new Map<ProfileGroup, ProfileBranch[]>([[root, []]]);

	const reached = new Set([root.pages[0].id]);
	const queue = [...reached];
	while (queue.length) {
		const from = queue.shift()!;
		for (const link of links) {
			const group = groupOf.get(link.to);
			if (link.from != from || !group || reached.has(link.to)) continue;
			reached.add(link.to);
			queue.push(link.to);
			if (branchesOf.has(group)) continue;
			const branches: ProfileBranch[] = [];
			branchesOf.set(group, branches);
			branchesOf.get(groupOf.get(from)!)!.push({ group, link, branches });
		}
		// Pages without a link of their own are still shown with their group, so what they open belongs there as well.
		if (!queue.length) {
			const page = [...branchesOf.keys()].flatMap(({ pages }) => pages).find(({ id }) => !reached.has(id));
			if (page) {
				reached.add(page.id);
				queue.push(page.id);
			}
		}
	}

	for (const branches of branchesOf.values()) branches.sort((a, b) => groups.indexOf(a.group) - groups.indexOf(b.group));
	return { branches: branchesOf.get(root)!, unlinked: groups.filter((group) => !branchesOf.has(group)) };
}
