/// <reference lib="deno.ns" />

import assert from "node:assert/strict";
import type { ActionInstance } from "../src/lib/ActionInstance.ts";
import type { Profile } from "../src/lib/Profile.ts";
import { arrangeGroups, findLinks, type ProfileBranch } from "../src/lib/profileLinks.ts";
import { groupProfiles } from "../src/lib/profileNames.ts";

// deno-lint-ignore no-explicit-any
type Settings = any;
type Slots = Settings[];

const DEVICE = "xx-1";

const key = (settings: Settings, children: Settings[] | null = null) =>
	({ settings, children: children?.map((settings) => ({ settings, children: null })) ?? null }) as unknown as ActionInstance;

/** Makes profiles from the settings of their keys, or only the names of the profiles that their keys open. */
function make(setup: { [id: string]: Slots | { keys?: Slots; dials?: Slots } }): { [id: string]: Profile } {
	const slots = (list: Slots = []) =>
		list.map((item) => (item == null ? null : typeof item == "string" ? key({ profile: item }) : item.settings ? item : key(item)));
	return Object.fromEntries(
		Object.entries(setup).map(([id, contents]) => {
			const { keys, dials } = Array.isArray(contents) ? { keys: contents, dials: [] } : contents;
			return [id, { device: DEVICE, id, keys: slots(keys), sliders: slots(dials), infobars: [] }];
		}),
	);
}

type Tree = { [group: string]: Tree };

/** What the overview shows: the groups that are opened from the first one, and the ones that cannot be. */
function arrange(setup: Parameters<typeof make>[0]) {
	const profiles = make(setup);
	const groups = groupProfiles(Object.keys(profiles)).flatMap((section) => section.groups);
	const root = groups.find(({ pages }) => pages[0].id == "Default") ?? groups[0];
	const { branches, unlinked } = arrangeGroups(root, groups, findLinks(profiles));
	const simplify = (branches: ProfileBranch[]): Tree => Object.fromEntries(branches.map(({ group, branches }) => [group.name, simplify(branches)]));
	return { tree: simplify(branches), unlinked: unlinked.map(({ name }) => name), branches };
}

Deno.test("Profiles that are opened from the first one are its branches, sorted by name", () => {
	const { tree, unlinked } = arrange({ Default: ["Music", null, "Audio"], Audio: [], Music: [] });
	assert.deepEqual(Object.keys(tree), ["Audio", "Music"]);
	assert.deepEqual(unlinked, []);
});

Deno.test("Links are followed to any depth", () => {
	const { tree, unlinked } = arrange({ Default: ["A"], A: ["B", "C"], B: ["D"], C: [], D: ["E"], E: [], Alone: [] });
	assert.deepEqual(tree, { A: { B: { D: { E: {} } }, C: {} } });
	assert.deepEqual(unlinked, ["Alone"]);
});

Deno.test("Links back and circles do not repeat anything", () => {
	assert.deepEqual(arrange({ Default: ["A", "Default"], A: ["B", "Default", "A"], B: ["A", "Default", "C"], C: ["B"] }).tree, { A: { B: { C: {} } } });
});

Deno.test("A profile that is opened from several places is shown where it takes the fewest presses", () => {
	const { tree, branches } = arrange({ Default: ["A", "D"], A: ["B"], B: ["C"], C: [], D: ["C"] });
	assert.deepEqual(tree, { A: { B: {} }, D: { C: {} } });
	assert.deepEqual(branches[1].branches[0].link, { from: "D", to: "C", controller: "Keypad", position: 0 });
	assert.deepEqual(arrange({ Default: ["A", "B"], A: ["B"], B: [] }).tree, { A: {}, B: {} });
});

Deno.test("Pages of one set stay together, whichever of them is linked", () => {
	const { tree, unlinked, branches } = arrange({ Default: ["Game_Page_2"], Game_Page_1: ["Map"], Game_Page_2: ["Chat"], Chat: [], Map: [] });
	assert.deepEqual(tree, { Game: { Chat: {}, Map: {} } });
	assert.deepEqual(unlinked, []);
	assert.equal(branches[0].link.to, "Game_Page_2");
});

Deno.test("Profiles that only lead to linked ones are still not linked", () => {
	const { tree, unlinked } = arrange({ Default: ["A"], A: [], X: ["A", "Y"], Y: ["X"] });
	assert.deepEqual(tree, { A: {} });
	assert.deepEqual(unlinked, ["X", "Y"]);
});

Deno.test("Setups without links or without a default profile work", () => {
	assert.deepEqual(arrange({ Default: [] }).tree, {});
	assert.deepEqual(arrange({ Default: ["Missing", {}, { profile: 3 }], A: [] }).unlinked, ["A"]);
	assert.deepEqual(arrange({ First: ["Second"], Second: [] }).tree, { Second: {} });
	assert.deepEqual(arrange({ Default: ["Folder/A"], "Folder/A": ["Folder/B"], "Folder/B": [] }).tree, { A: { B: {} } });
});

Deno.test("Keys that open one profile when tapped and another when held link to both", () => {
	const setup = { A: [], B: [], C: [], D: [] };
	assert.deepEqual(
		arrange({
			...setup,
			Default: [
				{ profile: "A", hold: "B" },
				{ tap: "C", hold: "D" },
			],
		}).unlinked,
		[],
	);
	assert.equal(findLinks(make({ Default: [{ tap: "A", hold: "A" }], A: [] })).length, 1);
});

Deno.test("Steps of a multi action link as well, but cannot be held", () => {
	const profiles = make({ Default: [null, key({}, [{ url: "x" }, { profile: "A", hold: "B" }])], A: [], B: [] });
	assert.deepEqual(findLinks(profiles), [{ from: "Default", to: "A", controller: "Keypad", position: 1 }]);
});

Deno.test("Dials link when they are pressed or turned", () => {
	const profiles = make({ Default: { dials: [null, { profile: "A", anticlockwise: "B", clockwise: "C", hold: "D" }] }, A: [], B: [], C: [], D: [] });
	assert.deepEqual(
		findLinks(profiles).map(({ to, controller, position }) => [to, controller, position]),
		["A", "B", "C"].map((to) => [to, "Encoder", 1]),
	);
	assert.deepEqual(findLinks(make({ Default: [{ clockwise: "A" }], A: [] })), []);
});

Deno.test("Switching the profile of another device is not a link", () => {
	assert.deepEqual(findLinks(make({ Default: [{ device: "xx-2", profile: "A" }], A: [] })), []);
	assert.equal(
		findLinks(
			make({
				Default: [
					{ device: DEVICE, profile: "A" },
					{ device: "", profile: "A" },
				],
				A: [],
			}),
		).length,
		2,
	);
});
