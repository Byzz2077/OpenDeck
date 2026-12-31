import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, savedInstance, STARTER_PACK, SWITCH_PROFILE, test, until } from "./harness.ts";

const profiles = {
	Default: { 0: savedInstance("Keypad.0", ECHO) },
	Steam_Page_1: { 0: savedInstance("Keypad.0", ECHO), 9: savedInstance("Keypad.9", SWITCH_PROFILE, { profile: "Default" }) },
	Steam_Page_2: { 0: savedInstance("Keypad.0", ECHO) },
	Friends: { 0: savedInstance("Keypad.0", ECHO) },
};

const pages = (app: App) => app.read(`profiles/${DEVICE}.json`).page_sets?.[0]?.pages;
const selected = (app: App) => app.read(`profiles/${DEVICE}.json`).selected_profile;
const action = (app: App, profile: string, position: number) => app.read(`profiles/${DEVICE}/${profile}.json`).keys[position]?.action.uuid ?? null;

async function openPanel(app: App) {
	if (!(await app.script("return !!document.querySelector('section[aria-label=Pages]')"))) await app.click("Add or change pages");
}

/** Clicks a button of the panel for pages, by the end of its label. */
const choose = (app: App, label: string) =>
	until(`${label} can be clicked`, () =>
		app.script(
			`const button = [...document.querySelectorAll("section[aria-label=Pages] button")]
				.find((button) => (button.getAttribute("aria-label") ?? button.innerText).trim().endsWith(arguments[0]) && !button.disabled);
			button?.click();
			return !!button;`,
			label,
		),
	);

test("Profiles can be connected as pages, whatever their names are", { profiles }, async (app) => {
	const { deck } = app;
	// They were connected by their names before.
	await until("the pages are known", () => pages(app));
	assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2"]);
	assert.equal(app.read(`profiles/${DEVICE}.json`).page_sets[0].name, "Steam");

	await app.click("Steam");
	await until("the first page is open", () => selected(app) == "Steam_Page_1");
	await openPanel(app);
	await choose(app, "Friends");
	await until("the profile is connected", () => pages(app)?.length == 3);
	assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2", "Friends"]);
	// Only what was added gets buttons.
	await until("it has buttons for pages", () => action(app, "Friends", 9));
	assert.deepEqual(
		[action(app, "Friends", 8), action(app, "Friends", 9), action(app, "Steam_Page_2", 8)],
		[`${STARTER_PACK}.previouspage`, `${STARTER_PACK}.nextpage`, null],
	);

	// Pages are sorted with the arrow keys as well.
	await app.script(
		`[...document.querySelectorAll("section[aria-label=Pages] button")].find((button) => button.getAttribute("aria-label") == "Page 3, Friends")
			.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));`,
	);
	await until("the order is saved", () => pages(app)?.[1] == "Friends");

	// The touch points of the device follow that order, and go around in a circle.
	await app.click("Page 2, Friends");
	await until("the page is open", () => selected(app) == "Friends");
	await until("the page is shown", () => deck.received("willAppear", "Friends.Keypad.0").length);
	await deck.press(9);
	await until("the next page is open", () => selected(app) == "Steam_Page_2");

	await openPanel(app);
	await choose(app, "New page");
	await until("there is a new page", () => pages(app)?.length == 4);
	assert.deepEqual(pages(app), ["Steam_Page_1", "Friends", "Steam_Page_2", "Steam 4"]);
	await until("the new page has buttons", () => action(app, "Steam 4", 9));
	assert.equal(selected(app), "Steam 4");
	await until("the device shows them", () => deck.image(8) && deck.image(9));
	await deck.press(9);
	await until("the first page is open again", () => selected(app) == "Steam_Page_1");

	await openPanel(app);
	await choose(app, "Disconnect Friends");
	await until("the profile is disconnected", () => pages(app)?.length == 3);
	assert.ok(app.read(`profiles/${DEVICE}/Friends.json`).keys[0]);
	await app.stop();
	await app.start();
	assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2", "Steam 4"]);
});

test("Buttons for pages do not replace what is on the touch points", { profiles }, async (app) => {
	await app.click("Default");
	await openPanel(app);
	await choose(app, "Steam");
	await until("the pages of both are connected", () => pages(app)?.length == 3);
	assert.deepEqual(pages(app), ["Default", "Steam_Page_1", "Steam_Page_2"]);
	await until("they have buttons", () => action(app, "Steam_Page_2", 9));
	assert.deepEqual(
		["Default", "Steam_Page_1", "Steam_Page_2"].map((profile) => action(app, profile, 9)),
		[`${STARTER_PACK}.nextpage`, SWITCH_PROFILE, `${STARTER_PACK}.nextpage`],
	);
});
