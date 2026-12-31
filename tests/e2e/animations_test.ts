import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, OPEN_URL, savedInstance, sleep, test, until } from "./harness.ts";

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
	await until("the picture is saved", () =>
		/^0-animation-[0-9a-f]{16}\.webp$/.test(app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0].image_override),
	);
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

/** The file of the animation that a key of a saved profile has. */
const animation = (app: App, position: number, profile = "Default") => {
	const folder = `images/${DEVICE}/${profile}/Keypad.${position}.0`;
	const files = app.files(folder).filter((name) => name.includes("-animation-"));
	if (files.length != 2 || !files[0].endsWith(".png") || !files[1].endsWith(".webp")) return null;
	const file = files[1];
	const saved = app.read(`profiles/${DEVICE}/${profile}.json`).keys[position]?.states[0].image_override;
	return saved == file ? { file, path: `${app.config}/${folder}/${file}` } : null;
};

const invoke = (app: App, command: string, args: { [name: string]: unknown }) =>
	app.script("window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])", command, args as never);

test("Animated pictures are written once and stay with their key", { profiles, settings: { assistant: true } }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	await app.selectKey(0);
	await choosePicture(app, "blinking.gif", "image/gif", blinking(100));
	const { file, path } = await until("the picture is saved", () => animation(app, 0));
	assert.deepEqual(app.files("images/.temporary"), []);

	// Other changes do not touch the file.
	const written = Deno.statSync(path).mtime!.getTime();
	for (const title of ["One", "Two"]) {
		await app.setTitle(title);
		await until("the title is saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0].text_override == title);
	}
	assert.equal(Deno.statSync(path).mtime!.getTime(), written);
	assert.equal(animation(app, 0)?.file, file);

	// Another picture takes its place.
	await choosePicture(app, "slower.gif", "image/gif", blinking(200));
	const slower = await until("the new picture is saved", () => {
		const saved = animation(app, 0);
		return saved && saved.file != file ? saved.file : null;
	});
	await plays(app, 0);

	// The picture is kept if the key does something else.
	await app.click("Change picture");
	await app.click("Change");
	await app.click("Open URL", "[role=option]");
	await until("the action is saved", () => app.read(`profiles/${DEVICE}/Default.json`).keys[0]?.action.uuid == OPEN_URL);
	await until("the picture is still there", () => animation(app, 0)?.file == slower);
	await plays(app, 0);

	// It is copied and moved along with the key.
	const context = (position: number) => ({ device: DEVICE, profile: "Default", controller: "Keypad", position });
	await invoke(app, "move_instance", { source: context(0), destination: context(2), retain: true });
	await until("the key is copied", () => animation(app, 2)?.file == slower);
	await invoke(app, "move_instance", { source: context(0), destination: context(3), retain: false });
	await until("the key is moved", () => animation(app, 3)?.file == slower && animation(app, 0) == null);
	assert.deepEqual(app.files(`images/${DEVICE}/Default/Keypad.0.0`), []);

	// An assistant can copy it, and so can a renamed profile.
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "Copy" });
	await ai.use("edit_draft", { draft, profile: "Default", keys: [{ slot: "key 5", copy_from: { slot: "key 4" } }] });
	assert.equal(animation(app, 4, `~draft-${draft}/1`)?.file, slower);
	assert.deepEqual(app.files("images/.temporary"), []);

	await app.click("Other");
	await until("the other profile is shown", () => deck.image(2) == null);
	await invoke(app, "rename_profile", { device: DEVICE, oldId: "Default", newId: "Renamed", retain: false });
	await until("the profile is renamed", () => animation(app, 2, "Renamed")?.file == slower);
	assert.deepEqual(app.files(`images/${DEVICE}/Default`), []);
});

test(
	"Animations from earlier versions still play",
	{
		profiles: {
			Default: { 0: { ...savedInstance("Keypad.0", ECHO), states: [{ ...savedInstance("Keypad.0", ECHO).states[0], image_override: "0-user.gif" }] } },
		},
	},
	async (app) => {
		const folder = `${app.config}/images/${DEVICE}/Default/Keypad.0.0`;
		Deno.mkdirSync(folder, { recursive: true });
		Deno.writeFileSync(
			`${folder}/0-user.gif`,
			Uint8Array.from(atob(blinking(100)), (character) => character.charCodeAt(0)),
		);
		await app.stop();
		await app.start();
		await plays(app, 0);
	},
);
