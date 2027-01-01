import assert from "node:assert/strict";
import { type App, DEVICE, ECHO, savedInstance, test, until } from "./harness.ts";

const profiles = {
	Default: { 0: savedInstance("Keypad.0", ECHO, { word: "hello" }) },
	Other: {},
};

const pageIsConnected = (app: App) =>
	until("the page is connected", () => app.script("return document.readyState == 'complete' && document.getElementById('word')?.dataset.connected == 'true'"));

test("Settings pages have the latest settings after their plugin was reloaded", { profiles }, async (app) => {
	await app.selectKey(0);
	await app.inPropertyInspector(async () => {
		await pageIsConnected(app);
		await app.type("#word", "changed");
	});
	await until("the plugin has the new settings", () => app.deck.received("didReceiveSettings", "Default.Keypad.0").length);

	await app.inPropertyInspector(() => app.script("document.getElementById('word').dataset.connected = 'old'"));
	await app.script("window.__TAURI__.event.emit('plugin_reloaded', 'test.sdPlugin')");
	await app.inPropertyInspector(async () => {
		await pageIsConnected(app);
		assert.equal(await app.script("return document.getElementById('word').value"), "changed");
	});
});

test("Windows of settings pages cover the app until they are closed", { profiles }, async (app) => {
	await app.selectKey(0);
	await app.inPropertyInspector(async () => {
		await pageIsConnected(app);
		await app.script("window.open('settings.html')");
	});
	const frame = () =>
		app.script(
			"const { left, right, width } = [...document.querySelectorAll('iframe')].find((frame) => frame.src.startsWith('http') && frame.clientHeight > 0).getBoundingClientRect(); return { left, width, overflow: right > innerWidth, most: width > innerWidth * 0.8 };",
		);
	await until("the page is large", async () => (await frame()).most);
	assert.equal((await frame()).overflow, false);
	await app.script("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))");
	await until("the page is back in its panel", async () => !(await frame()).most);
});

test("The window keeps the size that the user has given it", { profiles }, async (app) => {
	const width = () => app.script("return innerWidth");
	const initial = await width();
	await app.script("window.__TAURI__.window.getCurrentWindow().setSize(new window.__TAURI__.window.LogicalSize(innerWidth + 120, innerHeight))");
	await until("the window is larger", async () => (await width()) == initial + 120);
	await app.click("Other");
	await until("the other profile is open", () => app.read(`profiles/${DEVICE}.json`).selected_profile == "Other");
	// Plugins register their devices again when they are restarted.
	app.deck.send("registerDevice", { id: DEVICE, name: "Renamed Deck", rows: 2, columns: 4, encoders: 0, touchpoints: 2, infobars: 1, type: 9 });
	await until("the device has its new name", () => app.script("return !!document.querySelector('[role=grid][aria-label=\"Renamed Deck\"]')"));
	await new Promise((resolve) => setTimeout(resolve, 500));
	assert.equal(await width(), initial + 120);
});

test("Arrow keys reach every slot of the deck", { profiles }, async (app) => {
	const press = (key: string) =>
		app.script(
			`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: arguments[0], bubbles: true, cancelable: true }));
			const cells = [...document.querySelectorAll("[role=gridcell]")];
			return { focused: cells.indexOf(document.activeElement), reachable: cells.flatMap((cell, i) => (cell.tabIndex == 0 ? [i] : [])) };`,
			key,
		);
	await app.script("document.querySelectorAll('[role=gridcell]')[3].focus()");
	for (const [key, expected] of [
		["ArrowDown", 7],
		["ArrowDown", 10],
		["ArrowLeft", 9],
		["ArrowLeft", 8],
		["ArrowUp", 4],
		["End", 7],
		["Home", 4],
	] as const) {
		const { focused } = await press(key);
		assert.equal(focused, expected, key);
		await until(`only slot ${expected} can be reached with Tab`, async () => {
			const { reachable } = await press("Shift");
			return reachable.length == 1 && reachable[0] == expected;
		});
	}
});

test("New and default pictures are not moved like the one before", { profiles }, async (app) => {
	const state = () => app.read(`profiles/${DEVICE}/Default.json`).keys[0].states[0];
	const isCentred = ({ image_scale, image_x, image_y }: { image_scale: number; image_x: number; image_y: number }) =>
		image_scale == 100 && image_x == 0 && image_y == 0;
	const enlarge = async () => {
		await app.script(
			`const scale = document.querySelector('[aria-label="Picture size"]');
			scale.value = Math.log(200);
			scale.dispatchEvent(new Event("input", { bubbles: true }));
			scale.dispatchEvent(new Event("change", { bubbles: true }));`,
		);
		await until("the picture is larger", () => state().image_scale > 150);
	};
	await app.selectKey(0);
	await app.script("document.querySelector('[data-drop-icon]').click()");
	await until("the picture can be changed", () => app.script("return !!document.querySelector('[aria-label=\"Picture size\"]')"));

	await enlarge();
	await app.script(
		`const colour = [...document.querySelectorAll("#key-panel-look input[type=color]")].at(-1);
		colour.value = "#ff0000";
		colour.dispatchEvent(new Event("change", { bubbles: true }));`,
	);
	await until("the key has a colour", () => state().image_override);
	assert.ok(isCentred(state()));

	await enlarge();
	await app.click("Use default");
	await until("the key has its default picture", () => !state().image_override);
	assert.ok(isCentred(state()));
});
