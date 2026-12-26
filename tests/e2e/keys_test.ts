import assert from "node:assert/strict";
import { DEVICE, ECHO, MULTI_ACTION, OPEN_URL, savedInstance, sleep, SWITCH_PROFILE, test, until } from "./harness.ts";

const profiles = {
	Default: {
		0: savedInstance("Keypad.0", ECHO, { word: "hello" }, "Hello"),
		3: savedInstance("Keypad.3", SWITCH_PROFILE, { profile: "Other", hold: "Third" }),
	},
	Other: { 0: savedInstance("Keypad.0", ECHO, { word: "other" }) },
	Third: {},
};

const selected = (read: (path: string) => { selected_profile: string }) => read(`profiles/${DEVICE}.json`).selected_profile;

test("Keys of a saved profile are shown on the device and can be pressed", { profiles }, async (app) => {
	const { deck } = app;
	await until("the plugin knows about the key", () => deck.received("willAppear", "Default.Keypad.0").length);
	const image = await until("the key has an image", () => deck.image(0));
	assert.match(image, /^data:image\//);

	await deck.press(0);
	await until("the plugin was told about the press", () => deck.received("keyUp", "Default.Keypad.0").length);
	const [down] = deck.received("keyDown", "Default.Keypad.0");
	assert.deepEqual(down.payload.settings, { word: "hello" });
	assert.equal(down.action, ECHO);
});

test("Plugins can change what a key shows, and the user can override it", { profiles }, async (app) => {
	const { deck } = app;
	const [{ context }] = await until("the plugin knows about the key", () => deck.received("willAppear", "Default.Keypad.0").slice(0, 1));
	await app.selectKey(0);

	let before = await until("the key has an image", () => deck.image(0));
	const changed = (description: string) =>
		until(description, () => {
			const image = deck.image(0);
			const isNew = image && image != before;
			if (isNew) before = image;
			return isNew;
		});
	await app.setTitle("");
	await changed("the title is removed");
	deck.send("setTitle", { title: "From plugin" }, context);
	await changed("the title of the plugin is shown");
	await app.setTitle("Mine");
	await changed("the title of the user is shown");
	await until("the title is saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0].text_override == "Mine");
});

test("Settings pages of plugins match the app and save their settings", { profiles }, async (app) => {
	await app.selectKey(0);
	await app.inPropertyInspector(async () => {
		await until("the page is connected", () => app.script("return document.getElementById('word').dataset.connected == 'true'"));
		assert.equal(await app.script("return document.getElementById('word').value"), "hello");
		assert.equal(await app.script("return document.documentElement.classList.contains('opendeck_theme')"), true);
		await app.type("#word", "changed");
	});
	const [event] = await until("the plugin has the new settings", () => app.deck.received("didReceiveSettings", "Default.Keypad.0").slice(-1));
	assert.equal(event.payload.settings.word, "changed");

	// Changes from plugins are saved every 30 seconds.
	await until("the settings are saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[0].settings.word == "changed", 45_000);
});

test("Actions can be added to empty keys and removed again", { profiles }, async (app) => {
	const { deck } = app;
	await app.script("document.querySelectorAll('[role=gridcell]')[1].click()");
	await app.click("Echo", "[role=option]");
	await until("the plugin knows about the key", () => deck.received("willAppear", "Default.Keypad.1").length);
	const image = await until("the key has an image", () => deck.image(1));
	await app.click("Delete");
	await until("the plugin knows that it is gone", () => deck.received("willDisappear", "Default.Keypad.1").length);
	await until("the image is gone", () => deck.image(1) != image);
	await until("the change is saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[1] === null);
});

test("Changing the action of a key keeps its title", { profiles }, async (app) => {
	await app.selectKey(0);
	await app.click("Change");
	await app.click("Open URL", "[role=option]");
	const key = await until("the action is saved", () => {
		const key = app.read(`profiles/${DEVICE}/Default.json`).keys[0];
		return key.action.uuid == OPEN_URL && key;
	});
	assert.equal(key.states[0].text_override, "Hello");
	assert.deepEqual(key.settings, {});
});

test("Switch Profile opens one profile when tapped and another when held", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(3));

	await deck.press(3);
	await until("the other profile is open", () => selected((path) => app.read(path)) == "Other");
	await until("its key is shown", () => deck.received("willAppear", "Other.Keypad.0").length);
	assert.equal(deck.received("willDisappear", "Default.Keypad.0").length, 1);

	await app.click("Default");
	await until("the first profile is open", () => selected((path) => app.read(path)) == "Default");
	await deck.press(3, 900);
	await until("the third profile is open", () => selected((path) => app.read(path)) == "Third");
	await sleep(500);
	assert.equal(
		selected((path) => app.read(path)),
		"Third",
	);
});

test("The deck is not cleared when profiles are switched, and known images are shown at once", { profiles }, async (app) => {
	const { deck } = app;
	const open = async (name: string) => {
		const start = deck.events.length;
		await app.click(name);
		await until(`${name} is open`, () => selected((path) => app.read(path)) == name);
		await sleep(1000);
		return deck.events.slice(start).filter((event) => event.event == "setImage");
	};
	await until("the key has an image", () => deck.image(0));
	await sleep(1000);
	const image = deck.image(0);
	const others = [await open("Other"), await open("Third")];
	const images = await open("Default");

	for (const event of [...others.flat(), ...images]) assert.equal(typeof event.position, "number");
	const key = images.filter((event) => event.controller == "Keypad" && event.position == 0);
	assert.ok(key.length >= 2, "The known image should be followed by a new one");
	for (const event of key) assert.equal(event.image, image);
	// Slots without an action are still cleared.
	assert.ok(images.some((event) => event.position == 7 && event.image == null));
});

const circle = ["Default", "Second", "Third"];
const inCircle = Object.fromEntries(
	circle.map((name, i) => [
		name,
		{
			0: savedInstance("Keypad.0", SWITCH_PROFILE, { profile: circle[(i + 1) % 3] }, `${name} next`),
			1: savedInstance("Keypad.1", SWITCH_PROFILE, { profile: circle[(i + 2) % 3] }, `${name} back`),
			[2 + i]: savedInstance(`Keypad.${2 + i}`, ECHO, {}, name),
		},
	]),
);

test("The deck shows the right keys after profiles were switched very quickly", { profiles: inCircle }, async (app) => {
	const { deck } = app;
	const open = () => selected((path) => app.read(path));
	const shown = () => Array.from({ length: 8 }, (_, position) => deck.image(position) ?? null);
	await until("the keys have images", () => deck.image(0) && deck.image(1) && deck.image(2));

	const expected: { [profile: string]: (string | null)[] } = {};
	for (const name of ["Second", "Third", "Default"]) {
		await app.click(name);
		await until(`${name} is open`, () => open() == name);
		await sleep(1000);
		expected[name] = shown();
	}
	assert.equal(new Set(Object.values(expected).map((images) => images[0])).size, 3);

	for (let round = 0; round < 20; round++) {
		for (let press = 0; press < 12; press++) {
			await deck.press(Math.random() < 0.5 ? 0 : 1, Math.random() * 25);
			await sleep(Math.random() * [5, 15, 60][round % 3]);
		}
		await sleep(700);
		assert.deepEqual(shown(), expected[open()], `Round ${round} ended on ${open()}`);
	}
});

test(
	"Multi actions run their steps in order",
	{
		profiles: {
			Default: {
				0: {
					...savedInstance("Keypad.0", ECHO, { delays: [50, 50] }),
					action: { ...savedInstance("Keypad.0", ECHO).action, plugin: "opendeck", uuid: MULTI_ACTION, name: "Multi Action", property_inspector: "" },
					children: ["first", "second"].map((word, i) => ({ ...savedInstance("Keypad.0", ECHO, { word }), context: `Keypad.0.${i + 1}` })),
				},
			},
		},
	},
	async (app) => {
		await until("the steps are known", () => app.deck.received("willAppear", "Default.Keypad.0").length >= 2);
		await app.deck.press(0);
		await until("both steps have run", () => app.deck.received("keyUp", "Default.Keypad.0").length == 2);
		assert.deepEqual(
			app.deck.received("keyDown", "Default.Keypad.0").map(({ payload }) => payload.settings.word),
			["first", "second"],
		);
	},
);
