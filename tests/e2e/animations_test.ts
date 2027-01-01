import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, OPEN_URL, savedInstance, sleep, svg, test, until } from "./harness.ts";

const profiles = {
	Default: { 0: savedInstance("Keypad.0", ECHO), 1: savedInstance("Keypad.1", ECHO) },
	Other: {},
};

/** A GIF of a single pixel, that has the given colours in turns. */
function gif(milliseconds: number, colours: [number, number, number][]): string {
	const frames = colours.map((colour) => [
		...[0x21, 0xf9, 4, 0, milliseconds / 10, 0, 0, 0],
		// Each frame has colours of its own.
		...[0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, ...colour, 0, 0, 0, 2, 2, 0x44, 1, 0],
	]);
	return btoa(String.fromCharCode(...new TextEncoder().encode("GIF89a"), 1, 0, 1, 0, 0, 0, 0, ...frames.flat(), 0x3b));
}

const blinking = (milliseconds: number) =>
	gif(milliseconds, [
		[255, 0, 0],
		[0, 0, 255],
	]);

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

/** The colour of a key at a position, which is given as parts of its size. */
const colourAt = (app: App, image: string, x: number, y: number): Promise<number[]> =>
	app.script(
		`const [source, x, y] = arguments;
		const image = new Image();
		image.src = source;
		return image.decode().then(() => {
			const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
			const context = canvas.getContext("2d");
			context.drawImage(image, 0, 0);
			return [...context.getImageData(x * image.width, y * image.height, 1, 1).data.slice(0, 3)];
		});`,
		image,
		x,
		y,
	);

test("Overlays of plugins are drawn on top of pictures that the user has chosen", { profiles }, async (app) => {
	const { deck } = app;
	const [{ context }] = await until("the plugin knows about the key", () => deck.received("willAppear", "Default.Keypad.0").slice(0, 1));
	const url = (image: string) => `data:image/svg+xml;base64,${btoa(image)}`;
	const badge = (colour: string) =>
		url(`<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144"><rect x="96" width="48" height="48" fill="${colour}"/></svg>`);
	const isColour = async (image: string | null | undefined, x: number, y: number, expected: number[]) =>
		image != null && (await colourAt(app, image, x, y)).every((channel, i) => Math.abs(channel - expected[i]) < 40);
	const [yellow, green, purple, white] = [
		[255, 255, 0],
		[0, 255, 0],
		[128, 0, 128],
		[255, 255, 255],
	];
	await app.selectKey(0);

	// The image of the plugin is complete without it.
	deck.send("setImage", { image: url(svg("purple")), overlay: badge("yellow") }, context);
	await until("the image is shown", () => isColour(deck.image(0), 0.2, 0.2, purple));
	assert.ok(await isColour(deck.image(0), 0.85, 0.15, purple));

	await choosePicture(
		app,
		"white.png",
		"image/png",
		await app.script(
			`const canvas = Object.assign(document.createElement("canvas"), { width: 9, height: 9 });
		const context = canvas.getContext("2d");
		context.fillStyle = "white";
		context.fillRect(0, 0, 9, 9);
		return canvas.toDataURL().split(",")[1];`,
		),
	);
	await until("the picture is shown", () => isColour(deck.image(0), 0.2, 0.2, white));
	assert.ok(await isColour(deck.image(0), 0.85, 0.15, yellow));

	await choosePicture(app, "blinking.gif", "image/gif", blinking(100));
	for (const frame of await plays(app, 0)) assert.ok(await isColour(frame, 0.85, 0.15, yellow));
	deck.send("setImage", { image: url(svg("purple")), overlay: badge("lime") }, context);
	await until("the overlay changes", async () => {
		for (const frame of await plays(app, 0)) if (!(await isColour(frame, 0.85, 0.15, green))) return false;
		return true;
	});

	deck.send("setImage", { image: url(svg("purple")) }, context);
	await until("the overlay is removed", async () => {
		for (const frame of await plays(app, 0)) if (await isColour(frame, 0.85, 0.15, green)) return false;
		return true;
	});

	await app.setTitle("Saved");
	const saved = await until("the title is saved", () => {
		const [state] = app.read(`profiles/${DEVICE}/Default.json`).keys[0].states;
		return state.text_override == "Saved" && state;
	});
	assert.ok(!("image_overlay" in saved));
});

test("Animations are played at their speed without leaving out frames", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	await app.selectKey(0);
	const colours = Array.from({ length: 50 }, (_, i): [number, number, number] => [(i % 10) * 25, Math.floor(i / 10) * 50, 128]);
	// GIFs that are meant to have 30 frames per second have 33.
	await choosePicture(app, "fast.gif", "image/gif", gif(30, colours));
	await until("all frames were shown", () => new Set(images(app, 0, 0)).size > 50);

	const start = deck.events.length;
	await sleep(3000);
	const shown = images(app, 0, start);
	assert.ok(shown.length > 80 && shown.length < 110, `${shown.length} frames in 3 seconds`);
	// They are in order, as each one is followed by the same one in each round.
	const next = new Map<string | null, Set<string | null>>();
	for (const [i, image] of shown.slice(0, -1).entries()) next.set(image, (next.get(image) ?? new Set()).add(shown[i + 1]));
	const inOrder = [...next.values()].filter((images) => images.size == 1).length;
	assert.ok(inOrder >= 45, `only ${inOrder} of 50 frames were always followed by the same one`);
});

test("Animations never appear in another profile", { profiles: { Default: profiles.Default, Other: { 0: savedInstance("Keypad.0", ECHO) } } }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	const frames: { [profile: string]: string[] } = {};
	for (const [profile, colour] of Object.entries({ Default: 0, Other: 200 })) {
		await app.click(profile);
		await until("the profile is shown", () => app.script("return document.body.innerText.includes(arguments[0])", profile));
		await sleep(500);
		await app.selectKey(0);
		await choosePicture(
			app,
			`${profile}.gif`,
			"image/gif",
			gif(30, [
				[colour, 255, 0],
				[colour, 0, 255],
			]),
		);
		await until("the picture is saved", () => app.files(`images/${DEVICE}/${profile}/Keypad.0.0`).some((name) => name.endsWith(".webp")));
		frames[profile] = (await plays(app, 0)) as string[];
	}
	assert.ok(frames.Default.every((frame) => !frames.Other.includes(frame)));

	for (let i = 0; i < 24; i++) {
		await app.click(i % 2 ? "Other" : "Default");
		await sleep((i * 37) % 120);
	}
	for (const profile of ["Default", "Other", "Default"]) {
		await app.click(profile);
		// The app may still be opening profiles that were clicked before this one.
		await until(`${profile} is shown and stays open`, async () => {
			const start = deck.events.length;
			await sleep(500);
			return !deck.events.slice(start).some(({ event }) => event == "willAppear") && frames[profile].includes(deck.image(0)!);
		});
		const start = deck.events.length;
		await sleep(1000);
		const shown = images(app, 0, start);
		assert.ok(shown.length > 20, `only ${shown.length} frames were shown`);
		for (const image of shown) assert.ok(frames[profile].includes(image!), `a frame of another profile was shown in ${profile}`);
	}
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
	app.script("return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])", command, args as never);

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

	// An assistant can copy it, and so can a duplicate of the profile.
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "Copy" });
	await ai.use("edit_draft", { draft, profile: "Default", keys: [{ slot: "key 5", copy_from: { slot: "key 4" } }] });
	assert.equal(animation(app, 4, `~draft-${draft}/1`)?.file, slower);
	assert.deepEqual(app.files("images/.temporary"), []);

	await app.click("Other");
	await until("the other profile is shown", () => deck.image(2) == null);
	const { created } = await invoke(app, "change_profiles", { device: DEVICE, change: { type: "duplicate", id: "Default", name: "Copy" } });
	assert.equal(animation(app, 2, created)?.file, slower);
	await invoke(app, "change_profiles", { device: DEVICE, change: { type: "delete", pages: ["Default"] } });
	assert.deepEqual(app.files(`images/${DEVICE}/Default`), []);
	assert.equal(animation(app, 2, created)?.file, slower);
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

test("Pictures can be moved and enlarged", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	await app.selectKey(0);
	const black = [0, 0, 0];
	const isColour = async (image: string | null | undefined, x: number, expected: number[]) =>
		image != null && (await colourAt(app, image, x, 0.5)).every((channel, i) => Math.abs(channel - expected[i]) < 40);
	const press = (key: string, times: number, shiftKey = true) =>
		app.script(
			`const [key, times, shiftKey] = arguments;
			const frame = document.querySelector("#key-panel-look [role=application]");
			for (let i = 0; i < times; i++) frame.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey, bubbles: true }));`,
			key,
			times,
			shiftKey,
		);
	const saved = () => {
		const { image_scale, image_x, image_y } = app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0];
		return [image_scale, image_x, image_y];
	};

	const halves = await app.script(
		`const canvas = Object.assign(document.createElement("canvas"), { width: 300, height: 300 });
		const context = canvas.getContext("2d");
		context.fillStyle = "#00f";
		context.fillRect(0, 0, 150, 300);
		context.fillStyle = "#f00";
		context.fillRect(150, 0, 150, 300);
		return canvas.toDataURL().split(",")[1];`,
	);
	await choosePicture(app, "halves.png", "image/png", halves);
	await until("the picture is shown", async () => (await isColour(deck.image(0), 0.2, [0, 0, 255])) && isColour(deck.image(0), 0.8, [255, 0, 0]));
	await press("ArrowRight", 2);
	await until("the picture has moved", async () => (await isColour(deck.image(0), 0.1, black)) && isColour(deck.image(0), 0.6, [0, 0, 255]));
	await until("the position is saved", () => String(saved()) == "100,20,0");

	// The middle of the key stays where it is, and what is left of the picture goes out of it.
	await press("+", 6, false);
	await until("the picture is larger", async () => (await isColour(deck.image(0), 0.05, [0, 0, 255])) && isColour(deck.image(0), 0.95, [255, 0, 0]));

	// Another picture starts in the middle.
	await choosePicture(app, "blinking.gif", "image/gif", blinking(100));
	await plays(app, 0);
	await until("the position is reset", () => String(saved()) == "100,0,0");
	await press("ArrowRight", 3);
	await until("the animation has moved", async () => {
		for (const frame of await plays(app, 0)) if (!(await isColour(frame, 0.15, black)) || (await isColour(frame, 0.5, black))) return false;
		return true;
	});

	await app.click("Reset");
	await until("the animation is back", async () => {
		for (const frame of await plays(app, 0)) if (await isColour(frame, 0.15, black)) return false;
		return true;
	});
});
