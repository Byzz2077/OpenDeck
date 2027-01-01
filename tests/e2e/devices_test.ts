import assert from "node:assert/strict";
import { type App, DEVICE, DIAL, ECHO, MULTI_ACTION, savedInstance, sleep, test, TOGGLE_ACTION, until } from "./harness.ts";

const child = (slot: string, index: number) => ({ ...savedInstance(slot, ECHO), context: `${slot}.${index}` });
const group = (slot: string, uuid: string, settings = {}) => {
	const parent = savedInstance(slot, uuid, settings);
	parent.action.plugin = "opendeck";
	return { ...parent, children: [child(slot, 1), child(slot, 2)] };
};

const profiles = {
	Default: {
		0: savedInstance("Keypad.0", ECHO),
		1: group("Keypad.1", MULTI_ACTION, { delays: [1500, 0] }),
		2: group("Keypad.2", TOGGLE_ACTION),
	},
};

test("Plugins know about actions within other actions from the start", { profiles }, async ({ deck }) => {
	for (const slot of ["Default.Keypad.0.0", "Default.Keypad.1.1", "Default.Keypad.1.2", "Default.Keypad.2.1", "Default.Keypad.2.2"]) {
		await until(`the plugin knows about ${slot}`, () => deck.events.some((event) => event.event == "willAppear" && event.context == `${DEVICE}.${slot}`));
	}
});

test("Other keys can be pressed while a multi action is running", { profiles }, async ({ deck }) => {
	const pressed = (index: number) => deck.received("keyDown", "Default.Keypad.1").filter(({ context }) => context.endsWith(`.${index}`)).length;
	await deck.press(1);
	await until("the multi action has started", () => pressed(1));
	await deck.press(0);
	await until("the other key was handled", () => deck.received("keyUp", "Default.Keypad.0").length, 1000);
	assert.equal(pressed(2), 0, "the multi action was not running any more");

	// It can be started again in the meantime, but the steps of both are not mixed.
	await deck.press(1);
	await until("the second run is finished", () => pressed(2) == 2);
	const steps = deck.received("keyDown", "Default.Keypad.1").map(({ context }) => context.slice(-1));
	assert.deepEqual(steps, ["1", "2", "1", "2"]);
});

test("The brightness is saved and applied", { profiles }, async (app) => {
	const { deck } = app;
	const brightness = () => deck.events.findLast((event) => event.event == "setBrightness")?.brightness;
	await until("the saved brightness is applied", () => brightness() == 50);
	await app.invoke("set_settings", { settings: { ...(await app.invoke("get_settings")), brightness: 80 } });
	await until("the new brightness is applied", () => brightness() == 80);
	assert.equal(app.read("settings.json").brightness, 80);
});

test("Devices can be disconnected and connected again", { profiles }, async (app) => {
	const { deck } = app;
	await until("the key has an image", () => deck.image(0));
	deck.send("deregisterDevice", DEVICE);
	await until("the device is gone", async () => Object.keys(await app.invoke("get_devices")).length == 0);
	const start = deck.events.length;
	await deck.connect();
	await until("the key is shown again", () => deck.events.slice(start).some((event) => event.event == "setImage" && event.position == 0 && event.image));
	await deck.press(0);
	await until("the key works", () => deck.received("keyUp", "Default.Keypad.0").length);
});

test("Dials can be removed while they are drawn", { profiles, dials: 1 }, async (app) => {
	const slot = { device: DEVICE, profile: "Default", controller: "Encoder", position: 0 };
	const categories = await app.invoke("get_categories");
	const action = categories.Test.actions.find(({ uuid }: { uuid: string }) => uuid == DIAL);
	const image = await until("there is an image", () => app.deck.image(0));
	for (let i = 0; i < 10; i++) {
		await app.invoke("create_instance", { context: slot, action });
		// The window does not wait for an image before it does something else either.
		await app.script(
			`const [context, image] = arguments;
			for (let i = 0; i < 30; i++) window.__TAURI_INTERNALS__.invoke("update_image", { context, image, animation: null, temporary: false });
			window.__TAURI_INTERNALS__.invoke("remove_instance", { context: Object.values(context).join(".") + ".0" });`,
			slot,
			image,
		);
		await until("the dial is removed", async () => (await app.invoke("get_profile", { device: DEVICE, id: "Default" })).sliders[0] == null);
	}
	await app.deck.press(0);
	await until("keys still work", () => app.deck.received("keyUp", "Default.Keypad.0").length);
});

/** Installs a plugin that can not be started. */
function addBrokenPlugin(app: App) {
	app.write("plugins/broken.sdPlugin/manifest.json", {
		Name: "Broken",
		Author: "OpenDeck",
		Version: "1.0.0",
		Icon: "icon",
		Category: "Broken",
		CodePath: "plugin",
		OS: [{ Platform: "unknown" }],
		Actions: [{ Name: "Nothing", UUID: "broken.nothing", Icon: "icon", States: [{ Image: "icon" }] }],
	});
}

test("Plugins that can not be started can be removed", { profiles }, async (app) => {
	addBrokenPlugin(app);
	await app.invoke("reload_plugin", { id: "broken.sdPlugin" });
	assert.ok((await app.invoke("list_plugins")).some(({ id }: { id: string }) => id == "broken.sdPlugin"));
	await app.invoke("remove_plugin", { id: "broken.sdPlugin" });
	assert.ok(!app.files("plugins").includes("broken.sdPlugin"));
	assert.ok(!("Broken" in (await app.invoke("get_categories"))));
});

test("A plugin is still there after an update of it has failed", { profiles }, async (app) => {
	const { deck } = app;
	// An earlier attempt that was interrupted must not get in the way.
	app.write("temp/test.sdPlugin/old.json", {});
	const archive = `${app.home}/test.streamDeckPlugin`;
	Deno.mkdirSync(`${app.home}/test.sdPlugin`);
	Deno.writeTextFileSync(`${app.home}/test.sdPlugin/manifest.json`, "{}");
	const zip = await new Deno.Command("python3", { args: ["-m", "zipfile", "-c", archive, "test.sdPlugin"], cwd: app.home }).output();
	assert.ok(zip.success);

	const before = app.files("plugins/test.sdPlugin");
	const start = deck.events.length;
	await assert.rejects(app.invoke("install_plugin", { url: null, file: archive, fallbackId: null }), /manifest/);
	assert.deepEqual(app.files("plugins/test.sdPlugin"), before);
	await until("the plugin has started again", () => deck.events.slice(start).some((event) => event.event == "ready"));
	await sleep(200);
	await deck.connect();
	await deck.press(0);
	await until("the plugin works", () => deck.received("keyUp", "Default.Keypad.0").length);
});
