import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, MULTI_ACTION, savedInstance, sleep, STARTER_PACK, SWITCH_PROFILE, test, until } from "./harness.ts";

const echo = { 0: savedInstance("Keypad.0", ECHO) };
const open = (position: number, profile: string, title: string | null = null) => savedInstance(`Keypad.${position}`, SWITCH_PROFILE, { profile }, title);

const config = (app: App) => app.read(`profiles/${DEVICE}.json`);
const pages = (app: App, name?: string) => config(app).page_sets?.find((set: { name: string }) => !name || set.name == name)?.pages;
const selected = (app: App) => config(app).selected_profile;
const files = (app: App) => app.files(`profiles/${DEVICE}`).filter((file) => file.endsWith(".json"));
const key = (app: App, profile: string, position: number) => app.read(`profiles/${DEVICE}/${profile}.json`).keys[position];
const action = (app: App, profile: string, position: number) => key(app, profile, position)?.action.uuid ?? null;
const target = (app: App, profile: string, position: number) => key(app, profile, position).settings.profile;

const PANEL = "section[aria-label=Pages]";
const LIST = "li[data-item]";

async function openPanel(app: App) {
	if (!(await app.script("return !!document.querySelector(arguments[0])", PANEL))) await app.click("Sort, name and connect pages");
}

/** Opens a page, and waits until its keys work. */
async function show(app: App, label: string, id: string, selector?: string) {
	if (selected(app) == id) return;
	await app.click(label, selector);
	await until(`${id} is open`, () => selected(app) == id);
	await until(`${id} is shown`, () => app.deck.events.some(({ event, context }) => event == "willAppear" && context?.startsWith(`${DEVICE}.${id}.`)));
	// The window loads the profile after the device shows it.
	await until(`${id} is open in the window`, () =>
		app.script(
			`const page = document.querySelector("[role=group][aria-label=Pages] > [data-item][aria-pressed=true]");
			const tab = document.querySelector("nav [aria-current=true]");
			return (page ?? tab)?.dataset.item == arguments[0] && document.querySelector("h1 input")?.value == tab.innerText.trim();`,
			id,
		),
	);
}

/** Presses a key, and waits until the page is open that it leads to. */
async function follow(app: App, position: number, id: string) {
	const before = app.deck.events.length;
	await app.deck.press(position);
	await until(`key ${position} opens ${id}, instead of ${selected(app)}`, () => selected(app) == id);
	await until(`${id} is shown`, () =>
		app.deck.events.slice(before).some(({ event, context }) => event == "willAppear" && context?.startsWith(`${DEVICE}.${id}.`)),
	);
}

/** Waits until applications open the given profiles, which are saved after everything else. */
const applicationsOpen = (app: App, profiles: unknown) =>
	until("the profiles of applications are saved", () => {
		assert.deepEqual(app.read("applications.json"), profiles);
		return true;
	});

const moveWithArrow = (app: App, label: string, key: string) =>
	until(`${label} is shown`, () =>
		app.script(
			`const button = [...document.querySelectorAll("[data-drag]")].find((button) => button.getAttribute("aria-label") == arguments[0]);
			button?.dispatchEvent(new KeyboardEvent("keydown", { key: arguments[1], bubbles: true }));
			return !!button;`,
			label,
			key,
		),
	);

test(
	"Profiles can be connected as pages, whatever their names are",
	{
		profiles: {
			Default: echo,
			Steam_Page_1: { ...echo, 9: open(9, "Default", "Home") },
			Steam_Page_2: echo,
			Friends: echo,
		},
	},
	async (app) => {
		const { deck } = app;
		// They were connected by their names before.
		await until("the pages are known", () => pages(app));
		assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2"]);
		assert.equal(config(app).page_sets[0].name, "Steam");

		await show(app, "Steam", "Steam_Page_1");
		await openPanel(app);
		await app.click("Friends", `${PANEL} button`);
		await until("the profile is connected", () => pages(app)?.length == 3);
		assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2", "Friends"]);
		// Only what was added gets buttons.
		await until("it has buttons for pages", () => action(app, "Friends", 9));
		assert.deepEqual(
			[action(app, "Friends", 8), action(app, "Friends", 9), action(app, "Steam_Page_2", 8)],
			[`${STARTER_PACK}.previouspage`, `${STARTER_PACK}.nextpage`, null],
		);

		// The touch points of the device follow the order, and go around in a circle.
		await moveWithArrow(app, "Page 3, Friends", "ArrowLeft");
		await until("the order is saved", () => pages(app)?.[1] == "Friends");
		await show(app, "Page 2, Friends", "Friends");
		await follow(app, 9, "Steam_Page_2");

		// The plus adds a page right away.
		await app.click("Add a page");
		await until("there is a new page", () => pages(app)?.length == 4);
		assert.deepEqual(pages(app), ["Steam_Page_1", "Friends", "Steam_Page_2", "Steam 4"]);
		await until("the new page is open", () => selected(app) == "Steam 4");
		await until("the device shows its buttons", () => deck.image(8) && deck.image(9));
		await follow(app, 9, "Steam_Page_1");

		await openPanel(app);
		await app.click("Make it a profile of its own: Page 2");
		await until("the profile is disconnected", () => pages(app)?.length == 3);
		assert.ok(key(app, "Friends", 0));
		await app.stop();
		await app.start();
		assert.deepEqual(pages(app), ["Steam_Page_1", "Steam_Page_2", "Steam 4"]);
		await app.sees("Friends");
	},
);

const ids = ["GIFs 1", "GIFs 2", "GIFs 3", "GIFs 4"];
const gifs = {
	profiles: {
		Default: {
			4: savedInstance("Keypad.4", ECHO),
			0: open(0, "GIFs 1"),
			1: open(1, "GIFs 3", "Cats"),
			2: { ...savedInstance("Keypad.2", MULTI_ACTION), children: [{ ...open(2, "GIFs 1"), context: "Keypad.2.1" }] },
		},
		// The touch points open the previous and the next page.
		...Object.fromEntries(ids.map((id, i) => [id, { ...echo, 8: open(8, ids[(i + 3) % 4]), 9: open(9, ids[(i + 1) % 4]) }])),
	},
	files: {
		[`profiles/${DEVICE}.json`]: { selected_profile: "Default", page_sets: [{ name: "GIFs", pages: ids }] },
		"applications.json": { game: { [DEVICE]: "GIFs 1" }, other: { [DEVICE]: "GIFs 3" } },
	},
};

test("Keys still open the right page after profiles were renamed and pages were sorted", gifs, async (app) => {
	await show(app, "GIFs", "GIFs 1");
	const numbers = () =>
		app.script(`return [...document.querySelectorAll("[role=group][aria-label=Pages] > [data-drag]")].map((button) => button.innerText.trim() + button.title)`);
	// Numbers only say which place a page has.
	await until("its pages are shown", async () => (await numbers()).join() == "1Page 1,2Page 2,3Page 3,4Page 4");

	// Pages can be dragged by anything that is on them, which includes pictures.
	await openPanel(app);
	const grab = `${PANEL} [data-item='GIFs 3'] img`;
	await until("there is a picture", () => app.script("return !!document.querySelector(arguments[0])", grab));
	assert.equal(await app.script("return document.querySelector(arguments[0]).draggable", grab), false);
	await app.script(
		`const middle = (element) => {
			const { x, y, width, height } = element.getBoundingClientRect();
			return { clientX: x + width / 2, clientY: y + height / 2, bubbles: true, button: 0 };
		};
		const [from, to] = [document.querySelector(arguments[0]), document.querySelector(arguments[1])];
		from.dispatchEvent(new PointerEvent("pointerdown", middle(from)));
		window.dispatchEvent(new PointerEvent("pointermove", middle(to)));
		window.dispatchEvent(new PointerEvent("pointerup", middle(to)));`,
		grab,
		`${PANEL} [data-item='GIFs 1']`,
	);
	await until("the order is saved", () => pages(app)?.[0] == "GIFs 3");
	assert.deepEqual(pages(app), ["GIFs 3", "GIFs 1", "GIFs 2", "GIFs 4"]);
	await until("they are numbered again", async () => (await numbers()).join() == "1Page 1,2Page 2,3Page 3,4Page 4");

	// What opened the profile still opens its first page, and what opened a certain page still opens that one.
	await until("the keys open the new first page", () => {
		assert.deepEqual(
			[target(app, "Default", 0), target(app, "Default", 1), key(app, "Default", 2).children[0].settings.profile],
			["GIFs 3", "GIFs 3", "GIFs 3"],
		);
		return true;
	});
	await applicationsOpen(app, { game: { [DEVICE]: "GIFs 3" }, other: { [DEVICE]: "GIFs 3" } });
	// The touch points are not for certain pages any more, so that they follow every order.
	for (const id of ids) assert.deepEqual([action(app, id, 8), action(app, id, 9)], [`${STARTER_PACK}.previouspage`, `${STARTER_PACK}.nextpage`]);

	// The title is the name, which can have any characters. The open profile can be renamed as well.
	await app.script(
		`const field = document.querySelector("h1 input");
		field.value = arguments[0];
		field.dispatchEvent(new Event("change", { bubbles: true }));`,
		"Bilder für später",
	);
	await until("the profile is renamed", () => pages(app, "Bilder für später"));
	assert.deepEqual(files(app), ["Default.json", ...ids.map((id) => `${id}.json`)]);
	await show(app, "Default", "Default", "nav button");
	await follow(app, 0, "GIFs 3");
	await follow(app, 9, "GIFs 1");
	await app.stop();
	await app.start();
	await app.sees("Bilder für später");

	// Without its first page, the next one takes its place.
	await show(app, "Default", "Default", "nav button");
	await show(app, "Bilder für später", "GIFs 3", "nav button");
	await openPanel(app);
	await app.click("Delete: Page 1");
	await app.click("Delete? Delete: Page 1");
	await until("the page is deleted", () => !files(app).includes("GIFs 3.json"));
	assert.equal(selected(app), "GIFs 1");
	assert.equal(target(app, "Default", 0), "GIFs 1");
	await follow(app, 8, "GIFs 4");
	await follow(app, 9, "GIFs 1");
	await applicationsOpen(app, { game: { [DEVICE]: "GIFs 1" }, other: { [DEVICE]: "GIFs 1" } });
});

test(
	"Pressing a key never creates a profile",
	{
		profiles: { Default: { 0: savedInstance("Keypad.0", ECHO), 1: open(1, "Music"), 2: open(2, "Never there") }, Music: echo },
		files: { "applications.json": { player: { [DEVICE]: "Music" } } },
	},
	async (app) => {
		const { deck } = app;
		const marked = () =>
			app.script(
				`return [...document.querySelectorAll("[role=gridcell]")].flatMap((key, i) => key.getAttribute("aria-label").includes("does not exist") ? [i] : [])`,
			);
		await until("the missing profile is marked", async () => (await marked()).join() == "2");

		// A profile is only deleted with a second click.
		await app.click("Edit...");
		await app.click("Delete: Music");
		assert.ok(files(app).includes("Music.json"));
		await app.click("Delete? Delete: Music");
		await until("the profile is deleted", () => !files(app).includes("Music.json"));
		await until("its key is marked as well", async () => (await marked()).join() == "1,2");
		await applicationsOpen(app, {});

		await until("the key has an image", () => deck.image(1));
		const image = deck.image(1);
		await deck.press(1);
		await until("the key shows a warning", () => deck.image(1) != image);
		await until("the warning is gone", () => deck.image(1) == image);
		assert.equal(selected(app), "Default");
		assert.deepEqual(files(app), ["Default.json"]);

		// A new profile with that name takes its place.
		await app.type("form input", "Music");
		await app.click("Create");
		await until("the new profile is open", () => selected(app) == "Music");
		await show(app, "Default", "Default", "nav button");
		assert.deepEqual(await marked(), [2]);
		await deck.press(1);
		await until("its key opens it", () => selected(app) == "Music");
	},
);

test("Profiles can be duplicated with their pages, and get names of their own", gifs, async (app) => {
	await app.click("Edit...");
	await app.click("Duplicate: GIFs");
	await until("there is a copy", () => pages(app, "GIFs Copy"));
	const copies = pages(app, "GIFs Copy");
	assert.equal(copies.length, 4);
	assert.ok(copies.every((id: string) => !ids.includes(id) && key(app, id, 0)));
	// Its pages open each other.
	assert.deepEqual([target(app, copies[0], 8), target(app, copies[0], 9), target(app, "GIFs 1", 9)], [copies[3], copies[1], "GIFs 2"]);

	// A name can move it to a folder, and names are not used twice.
	await app.click("Rename: GIFs Copy");
	await app.type(`${LIST} input`, "gifs");
	await app.script(`document.querySelector("${LIST} input").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))`);
	await until("the field is closed", () => app.script(`return !document.querySelector("${LIST} input")`));
	assert.ok(pages(app, "GIFs Copy"));
});

test("Titles of pages do not have numbers that would be wrong later", gifs, async (app) => {
	await show(app, "GIFs", "GIFs 1");
	await openPanel(app);
	const title = (page: number, text: string) =>
		app.script(
			`const field = document.querySelector("${PANEL} input[aria-label='Name of page " + arguments[0] + "']");
			field.value = arguments[1];
			field.dispatchEvent(new Event("change", { bubbles: true }));`,
			page,
			text,
		);
	await title(2, "Cats");
	await until("the title is saved", () => config(app).names["GIFs 2"] == "Cats");
	await title(3, "GIFs 1");
	await until("the number is not taken over", () => app.script(`return document.querySelector("${PANEL} input[aria-label='Name of page 3']").value == ""`));
	assert.equal(config(app).names["GIFs 3"], "");
	await moveWithArrow(app, "Page 2, Cats", "ArrowLeft");
	await until("it is the first page", () => pages(app)?.[0] == "GIFs 2");
	await app.click("Page 1, Cats");
	await until("it is open", () => selected(app) == "GIFs 2");
});

test(
	"Touch points that are for a certain page stay like that",
	{
		...gifs,
		profiles: {
			...gifs.profiles,
			"GIFs 1": { ...echo, 8: open(8, "GIFs 4", "Cats"), 9: open(9, "GIFs 3") },
			"GIFs 2": { ...echo, 8: { ...open(8, "GIFs 1"), settings: { profile: "GIFs 1", hold: "Audio" } }, 9: open(9, "GIFs 3") },
			Audio: echo,
		},
	},
	async (app) => {
		await show(app, "GIFs", "GIFs 1");
		await moveWithArrow(app, "Page 4", "ArrowLeft");
		await until("the order is saved", () => pages(app)?.[2] == "GIFs 4");
		await until("the other touch points follow the order", () => action(app, "GIFs 2", 9) == `${STARTER_PACK}.nextpage`);
		assert.deepEqual([target(app, "GIFs 1", 8), target(app, "GIFs 1", 9)], ["GIFs 4", "GIFs 3"]);
		// What is opened when it is held does not keep it from following the order.
		assert.equal(action(app, "GIFs 2", 8), `${STARTER_PACK}.previouspage`);
		assert.deepEqual(key(app, "GIFs 2", 8).settings, { hold: "Audio" });
		await app.click("Add a page");
		await until("the new page has buttons", () => action(app, "GIFs 5", 9));
		assert.deepEqual(key(app, "GIFs 5", 8).settings, { hold: "Audio" });
	},
);

const selectTouchPoint = (app: App, number: number) =>
	until(`touch point ${number} is selected`, () =>
		app.script(
			`const [number] = arguments;
			[...document.querySelectorAll("[role=gridcell]")].find((key) => key.getAttribute("aria-label").includes("ouch point " + number))?.click();
			return document.querySelector("#key-panel-look")?.innerText.includes("ouch point " + number);`,
			number,
		),
	);

const buttons = { 8: savedInstance("Keypad.8", `${STARTER_PACK}.previouspage`), 9: savedInstance("Keypad.9", `${STARTER_PACK}.nextpage`) };

test(
	"Buttons for pages open another profile when they are held",
	{ ...gifs, profiles: { Default: echo, Audio: echo, ...Object.fromEntries(ids.map((id) => [id, { ...echo, ...buttons }])) } },
	async (app) => {
		const { deck } = app;
		/** Holds a key, and lets go of it on the page that it opens. */
		const hold = async (position: number, id: string) => {
			deck.keyDown(position);
			await until(`${id} is open`, () => selected(app) == id);
			deck.keyUp(position);
			await sleep(500);
			assert.equal(selected(app), id);
		};
		await show(app, "GIFs", "GIFs 1");
		await follow(app, 9, "GIFs 2");
		await follow(app, 9, "GIFs 3");
		await hold(8, "Default");

		// The next page is opened however long the key is pressed, until something else is chosen.
		await show(app, "GIFs", "GIFs 1", "nav button");
		await deck.press(9, 900);
		await until("the next page is open", () => selected(app) == "GIFs 2");
		await show(app, "Page 1", "GIFs 1");
		await selectTouchPoint(app, 2);
		await app.click("Do something else when held");
		await app.click("Audio", "[role=group][aria-label=Hold] button");
		await until("it is saved", () => key(app, "GIFs 1", 9).settings.hold == "Audio");
		await hold(9, "Audio");

		// What is done by default can be turned off.
		await show(app, "GIFs", "GIFs 1", "nav button");
		await selectTouchPoint(app, 1);
		await app.click("Hold");
		await app.click("Do nothing when held");
		await until("it is saved", () => key(app, "GIFs 1", 8).settings.hold === "");
		await deck.press(8, 900);
		await until("the previous page is open", () => selected(app) == "GIFs 4");
	},
);

test("Profiles can be sorted, and keep their order", { profiles: { Default: echo, Audio: echo, Music: echo, "Work/Mail": echo } }, async (app) => {
	const names = (selector: string) => app.script("return [...document.querySelectorAll(arguments[0])].map((item) => item.innerText.trim())", selector);
	const BAR = "nav [data-item]";
	// They are sorted by name at first.
	await until("the profiles are shown", async () => (await names(BAR)).join() == "Default,Audio,Music,Mail");
	await app.script(`document.querySelector("nav [data-item=Music]").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));`);
	await until("the order is saved", () => config(app).order?.join() == "Default,Music,Audio,Work/Mail");

	await app.click("Edit...");
	await app.click("Duplicate: Music");
	await until("the copy is behind the original", async () => (await names(BAR)).join() == "Default,Music,Music Copy,Audio,Mail");
	await app.stop();
	await app.start();
	await until("the order is the same after a restart", async () => (await names(BAR)).join() == "Default,Music,Music Copy,Audio,Mail");
});

test("The colour of a profile stays with it", gifs, async (app) => {
	await show(app, "GIFs", "GIFs 1");
	await app.click("Choose profile colour");
	await app.click("Colour 5");
	await until("the colour is saved", () => config(app).colours?.["GIFs 1"]);
	await moveWithArrow(app, "Page 2", "ArrowLeft");
	await until("it belongs to the new first page", () => config(app).colours["GIFs 2"]);
	assert.deepEqual(config(app).colours, { "GIFs 2": "green" });
});

test("A profile that is opened while the window is still loading stays open", gifs, async (app) => {
	for (let i = 0; i < 5; i++) {
		const id = selected(app) == "Default" ? "GIFs 1" : "Default";
		await show(app, id == "Default" ? id : "GIFs", id, "nav button");
		await until("it is marked", () =>
			app.script("return document.querySelector('nav button[aria-current=true]')?.innerText.trim() == arguments[0]", id == "Default" ? id : "GIFs"),
		);
		await app.stop();
		await app.start();
	}
});
