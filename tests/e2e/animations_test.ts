import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, savedInstance, sleep, test, until } from "./harness.ts";

const profiles = {
	Default: { 0: savedInstance("Keypad.0", ECHO), 1: savedInstance("Keypad.1", ECHO) },
	Other: {},
};

/** A GIF of a single pixel, that is red and blue in turns. */
function blinking(milliseconds: number): string {
	const frame = (pixel: number) => [0x21, 0xf9, 4, 0, milliseconds / 10, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, pixel, 1, 0];
	const header = [...new TextEncoder().encode("GIF89a"), 1, 0, 1, 0, 0x91, 0, 0];
	const colours = [255, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0];
	return btoa(String.fromCharCode(...header, ...colours, ...frame(0x44), ...frame(0x4c), 0x3b));
}

/** Chooses a picture for the selected key, in the same way as with the file dialog. */
async function choosePicture(app: App, name: string, type: string, base64: string) {
	if (!(await app.script("return !!document.querySelector('#key-panel-look input[type=file]')"))) await app.click("Change picture");
	await until("there is a file field", () =>
		app.script(
			`const [name, type, base64] = arguments;
			const field = document.querySelector("#key-panel-look input[type=file]");
			if (!field) return false;
			const files = new DataTransfer();
			files.items.add(new File([Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))], name, { type }));
			field.files = files.files;
			field.dispatchEvent(new Event("change"));
			return true;`,
			name,
			type,
			base64,
		),
	);
}

/** The images that were sent to a key since an event. */
const images = ({ deck }: App, position: number, start: number): (string | null)[] =>
	deck.events
		.slice(start)
		.filter((event) => event.event == "setImage" && event.controller == "Keypad" && event.position == position)
		.map(({ image }) => image);

/** Waits until a key shows several images in turns, and returns them. */
const plays = (app: App, position: number) => {
	const start = app.deck.events.length;
	return until(`key ${position + 1} plays an animation`, () => {
		const last = images(app, position, start).slice(-6);
		const isPlaying = last.length == 6 && new Set(last).size == 2 && last.every((image, i) => i == 0 || image != last[i - 1]);
		return isPlaying ? [...new Set(last)].sort() : null;
	});
};

const isStill = async (app: App, position: number) => {
	const start = app.deck.events.length;
	const shown = app.deck.image(position);
	await sleep(1000);
	for (const image of images(app, position, start)) assert.equal(image, shown);
};

test("Keys play animated pictures", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	await app.selectKey(0);
	await choosePicture(app, "blinking.gif", "image/gif", blinking(100));
	const frames = await plays(app, 0);
	await isStill(app, 1);

	// The title is drawn on top of each frame.
	await app.setTitle("Live");
	const titled = await until("the title is shown", async () => {
		const titled = await plays(app, 0);
		return titled.every((frame) => !frames.includes(frame)) ? titled : null;
	});

	// It keeps playing while the key is pressed.
	deck.keyDown(0);
	const pressed = await until("the key is shown as pressed", async () => {
		const pressed = await plays(app, 0);
		return pressed.every((frame) => !titled.includes(frame)) ? pressed : null;
	});
	assert.equal(pressed.length, 2);
	deck.keyUp(0);
	await until("the key is shown as released", async () => (await plays(app, 0)).every((frame) => titled.includes(frame)));

	// It only plays while its profile is open.
	await app.click("Other");
	await until("the other profile is shown", () => deck.image(0) == null);
	await isStill(app, 0);
	await app.click("Default");
	assert.deepEqual(await plays(app, 0), titled);

	// The file is used after a restart.
	await until("the picture is saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0].image_override == "0-user.gif");
	await app.stop();
	await app.start();
	await plays(app, 0);

	await app.selectKey(0);
	await app.click("Delete");
	await until("the key is empty", () => deck.image(0) == null);
	await isStill(app, 0);
});

test("Animated pictures can be replaced by still ones", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	await app.selectKey(0);
	await choosePicture(app, "blinking.gif", "image/gif", blinking(100));
	await plays(app, 0);

	await app.click("Use default");
	await sleep(500);
	await isStill(app, 0);
	assert.match(deck.image(0)!, /^data:image\//);

	const before = deck.image(0);
	await choosePicture(app, "damaged.gif", "image/gif", btoa("GIF89a"));
	await isStill(app, 0);
	assert.equal(deck.image(0), before);
});
