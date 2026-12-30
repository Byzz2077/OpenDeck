import assert from "node:assert/strict";
import { savedInstance, SWITCH_PROFILE, test, until } from "./harness.ts";

/** A profile with keys that open others. */
const opens = (...targets: string[]) => Object.fromEntries(targets.map((profile, i) => [i, savedInstance(`Keypad.${i}`, SWITCH_PROFILE, { profile })]));

const profiles = {
	Default: opens("Tools", "Music"),
	Music: opens("Default"),
	Tools: opens("Default", "Tools_Images", "Tools_Text"),
	Tools_Images: opens("Tools", "Filters"),
	Tools_Text: opens("Tools"),
	Filters: opens("Tools_Images"),
	Alone: opens("Tools"),
};

test("The overview shows profiles below the ones that open them", { profiles }, async (app) => {
	await app.click("Overview");
	const levels = await until("all profiles are shown", async () => {
		const levels = await app.script(
			`const section = document.querySelector("section[aria-label=Overview]");
			return Object.fromEntries([...section.querySelectorAll("li")].map((item) => {
				let level = 0;
				for (let list = item.closest("ul"); list && section.contains(list); list = list.parentElement.closest("ul")) level++;
				return [item.querySelector("button").getAttribute("aria-label"), level];
			}));`,
		);
		return Object.keys(levels).length == 5 ? levels : undefined;
	});
	assert.deepEqual(levels, { Music: 1, Tools: 1, "Tools Images": 2, Filters: 3, "Tools Text": 2 });

	// Only what cannot be opened from the first deck is listed separately.
	const unlinked = await app.script(
		`const heading = [...document.querySelectorAll("h2")].find((element) => element.innerText.startsWith("Not linked"));
		return [...heading.parentElement.querySelectorAll("button")].map((button) => button.getAttribute("aria-label"));`,
	);
	assert.deepEqual(unlinked, ["Alone"]);

	// The key that opens a profile is shown with it.
	await app.click("Filters");
	await app.sees("Tools Images, Key 2");
});

test("The lines in the overview meet the first deck", { profiles }, async (app) => {
	await app.click("Overview");
	// The first deck is level with the middle of its own branches, whatever is below the last of them.
	const offset = () =>
		app.script(
			`const middle = (element) => { const { top, height } = element.getBoundingClientRect(); return top + height / 2; };
			const section = document.querySelector("section[aria-label=Overview]");
			const cards = [...section.querySelector("ul").children].map((item) => middle(item.firstElementChild));
			const deck = middle([...section.querySelectorAll("button")].find((button) => button.innerText.trim() == "Default"));
			return cards.length == 2 ? { above: deck - cards[0], below: cards[1] - deck } : null;`,
		);
	await until("the lines meet", async () => {
		const distance = await offset();
		return distance && distance.above >= -1 && distance.below >= -1;
	});
});
