import assert from "node:assert/strict";
import { AiApp, BAR, DEVICE, ECHO, MULTI_ACTION, OPEN_URL, RUN_COMMAND, savedInstance, svg, SWITCH_PROFILE, test, TOGGLE_ACTION, until } from "./harness.ts";

const settings = { assistant: true };
const profiles = {
	Default: { 0: savedInstance("Keypad.0", ECHO, { word: "mine", api_token: "secret" }, "Mine"), 1: savedInstance("Keypad.1", ECHO, { word: "old" }, "Old") },
};

/** Makes and submits a draft that changes one profile. */
async function submit(ai: AiApp, title: string, keys: object[], profile = "Default", options = {}) {
	const { draft } = await ai.use("create_draft", { title });
	await ai.use("edit_draft", { draft, profile, keys, ...options });
	return { draft, ...(await ai.use("submit_draft", { draft, summary: `${title}.` })) };
}

const shown = async (ai: AiApp) => (await ai.use("get_decks")).decks[0];

test("The assistant is off until it is turned on", { profiles }, async (app) => {
	assert.equal(app.files("").includes("assistant.json"), false);
	await app.click("Assistant");
	await app.click("Turn on");
	const ai = await app.connectAi();
	assert.equal((await shown(ai)).name, "Test Deck");
	await app.click("Assistant", "aside [role=switch]");
	await until("requests are refused", () =>
		ai.use("get_decks").then(
			() => false,
			(error) => error.message.includes("turned off"),
		),
	);
});

test("Invalid requests are refused without changing anything", { settings, profiles }, async (app) => {
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "Invalid" });
	const edit = (keys: object[], profile = "Default") => ai.use("edit_draft", { draft, profile, keys });
	await assert.rejects(edit([{ slot: "key 9", action: ECHO }]), /no slot/);
	await assert.rejects(
		edit([
			{ slot: "key 3", action: ECHO },
			{ slot: "key 4", action: "missing" },
		]),
		/no action missing/,
	);
	await assert.rejects(edit([{ slot: "key 3", action: BAR }]), /does not work there/);
	await assert.rejects(edit([{ slot: "key 3", action: ECHO }], "Typo"), /no profile Typo/);
	await assert.rejects(edit([{ slot: "key 3", action: ECHO }], "~draft-9/1"));
	await assert.rejects(ai.use("get_profile", { profile: "~draft-1/1" }));
	await assert.rejects(ai.use("submit_draft", { draft, summary: "Nothing" }), /does not change anything/);
	await assert.rejects(ai.use("press_key", { slot: "key 1" }), /not allowed/);

	const slots = await ai.slots();
	assert.deepEqual(Object.keys(slots), ["key 1", "key 2"]);
	assert.equal(slots["key 1"].settings.api_token, "[hidden]");
});

test("Drafts can be tried, adjusted, accepted and undone", { settings, profiles }, async (app) => {
	const { deck } = app;
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "Music controls" });
	await ai.use("edit_draft", {
		draft,
		profile: "Default",
		keys: [
			{ slot: "key 2", settings: { word: "new" }, title: "New" },
			{ slot: "key 3", action: ECHO, settings: { word: "play" }, title: "Play", image: svg("#7fe0b8") },
			{ slot: "key 5", action: RUN_COMMAND, settings: { down: "true" } },
			{ slot: "touch 1", action: SWITCH_PROFILE, settings: { profile: "Music" } },
			{ slot: "infobar 1", action: BAR },
		],
	});
	await ai.use("edit_draft", {
		draft,
		profile: "Music",
		new_profile: true,
		keys: [
			{
				slot: "key 1",
				action: MULTI_ACTION,
				steps: [
					{ action: ECHO, settings: { word: "a" } },
					{ action: ECHO, settings: { word: "b" } },
				],
				title: "Both",
			},
		],
	});
	await ai.use("submit_draft", { draft, summary: "Play and a new page." });
	assert.equal(app.read(`profiles/${DEVICE}/Default.json`).keys[2], null);

	// It is shown on the device, but nothing else has changed.
	await app.click("Assistant");
	await app.sees("Test AI suggests");
	await app.click("Try it on the deck");
	await app.sees("This is a draft");
	assert.equal((await shown(ai)).shown, "a draft");
	await until("the draft is on the device", () => deck.image(2));
	assert.equal(app.read(`profiles/${DEVICE}/Default.json`).keys[2], null);

	// The assistant has to look at what the user has adjusted before it changes the same key.
	await app.selectKey(2);
	await app.setTitle("Pause");
	const edit = { draft, profile: "Default", keys: [{ slot: "key 3", settings: { word: "pause" } }] };
	await until("the edit is refused", () =>
		ai.use("edit_draft", edit).then(
			() => false,
			(error) => error.message.includes("the user has adjusted key 3"),
		),
	);
	const current = (await ai.use("get_draft", { draft })).profiles.Default;
	assert.deepEqual(current.adjusted_by_user, ["key 3"]);
	assert.equal(current.slots["key 3"].title, "Pause");
	await ai.use("edit_draft", edit);
	await ai.use("submit_draft", { draft, summary: "Pause and a new page." });

	// A link between two profiles of the draft stays inside of it.
	await deck.press(8);
	await until("the other profile of the draft is open", () => deck.received("willAppear", `~draft-${draft}/2.Keypad.0`).length);
	assert.deepEqual((await shown(ai)).profiles, ["Default"]);
	await app.click("Done trying");
	await until("the normal profile is open", async () => (await shown(ai)).shown == "Default");
	// The window goes back to the draft once it has loaded the profile, which is a moment later.
	await app.sees("Test AI suggests");

	// Keys that the user has changed in the meantime are kept.
	await app.click("Deck");
	await app.selectKey(1);
	await app.setTitle("Changed");
	await until("the title is saved", async () => (await ai.slots())["key 2"].title == "Changed");
	await app.click("Assistant");
	await app.sees("changed this key yourself");
	await app.click("keys on my deck");
	const slots = await until("the draft is accepted", async () => {
		const slots = await ai.slots();
		return slots["key 3"] ? slots : undefined;
	});
	assert.equal(slots["key 2"].title, "Changed");
	assert.equal(slots["key 3"].title, "Pause");
	assert.equal(slots["key 3"].settings.word, "pause");
	assert.ok(slots["key 5"] && slots["touch 1"] && slots["infobar 1"]);
	assert.equal((await ai.slots("Music"))["key 1"].steps.length, 2);
	const pictures = app.files(`images/${DEVICE}/Default/Keypad.2.0`).filter((file) => file.includes("user"));
	assert.equal(pictures.length, 1);
	assert.match(pictures[0], /^0-user-[0-9a-f]{16}\.svg$/);

	// So are keys that were changed after accepting it.
	await app.click("Deck");
	await app.selectKey(4);
	await app.setTitle("Later");
	await until("the title is saved", async () => (await ai.slots())["key 5"].title == "Later");
	await app.click("Assistant");
	await app.click("Undo");
	const after = await until("the draft is undone", async () => {
		const slots = await ai.slots();
		return slots["key 3"] ? undefined : slots;
	});
	assert.equal(after["key 2"].title, "Changed");
	assert.equal(after["key 5"].title, "Later");
	assert.deepEqual((await shown(ai)).profiles, ["Default"]);
});

test("Keys can be swapped with their images", { settings, profiles }, async (app) => {
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "Swap" });
	await ai.use("edit_draft", {
		draft,
		profile: "Default",
		keys: [
			{ slot: "key 1", image: svg("#ff0000") },
			{ slot: "key 2", image: svg("#0000ff") },
		],
	});
	await ai.use("edit_draft", {
		draft,
		profile: "Default",
		keys: [
			{ slot: "key 1", copy_from: { slot: "key 2" } },
			{ slot: "key 2", copy_from: { slot: "key 1" } },
		],
	});
	const image = (position: number) => {
		const folder = `images/${DEVICE}/~draft-${draft}/1/Keypad.${position}.0`;
		const files = app.files(folder).filter((name) => name.endsWith(".svg"));
		assert.equal(files.length, 1);
		return Deno.readTextFileSync(`${app.config}/${folder}/${files[0]}`);
	};
	assert.match(image(0), /#0000ff/);
	assert.match(image(1), /#ff0000/);
});

test("Several edits of the same key build on each other", { settings, profiles }, async (app) => {
	const ai = await app.connectAi();
	const { draft } = await ai.use("create_draft", { title: "States" });
	const steps = ["a", "b"].map((word) => ({ action: ECHO, settings: { word } }));
	await ai.use("edit_draft", {
		draft,
		profile: "Default",
		keys: [
			{ slot: "key 3", action: TOGGLE_ACTION, steps },
			{ slot: "key 3", state: 0, image: svg("#ff0000") },
			{ slot: "key 1", settings: { word: "changed" } },
			{ slot: "key 3", state: 1, image: svg("#0000ff") },
			{ slot: "key 1", title: "Changed" },
		],
	});
	const image = (state: number) => {
		const folder = `images/${DEVICE}/~draft-${draft}/1/Keypad.2.0`;
		const file = app.files(folder).find((name) => name.startsWith(`${state}-user-`));
		return Deno.readTextFileSync(`${app.config}/${folder}/${file}`);
	};
	assert.match(image(0), /#ff0000/);
	assert.match(image(1), /#0000ff/);

	const { slots } = (await ai.use("get_draft", { draft })).profiles.Default;
	assert.equal(slots["key 3"].steps.length, 2);
	assert.equal(slots["key 1"].settings.word, "changed");
	assert.equal(slots["key 1"].title, "Changed");

	// Clearing a key or copying another one to it still starts over.
	await ai.use("edit_draft", {
		draft,
		profile: "Default",
		keys: [
			{ slot: "key 1", title: "Gone" },
			{ slot: "key 1", copy_from: { slot: "key 2" } },
			{ slot: "key 2", title: "Gone" },
			{ slot: "key 2", clear: true },
		],
	});
	const after = (await ai.use("get_draft", { draft })).profiles.Default.slots;
	assert.equal(after["key 1"].title, "Old");
	assert.equal(after["key 2"], undefined);
});

test("Only small and harmless changes are made without asking", { settings: { assistant: true, assistant_small_changes: true }, profiles }, async (app) => {
	const ai = await app.connectAi();
	assert.equal((await submit(ai, "Small", [{ slot: "key 3", action: ECHO, title: "Quick" }])).status, "accepted");
	assert.equal((await ai.slots())["key 3"].title, "Quick");

	assert.notEqual((await submit(ai, "Command", [{ slot: "key 4", action: RUN_COMMAND, settings: { down: "true" } }])).status, "accepted");
	assert.notEqual(
		(
			await submit(
				ai,
				"Many",
				[5, 6, 7].map((key) => ({ slot: `key ${key}`, action: ECHO })),
			)
		).status,
		"accepted",
	);
	assert.notEqual((await submit(ai, "Page", [{ slot: "key 1", action: ECHO }], "Page", { new_profile: true })).status, "accepted");
	assert.deepEqual(Object.keys(await ai.slots()), ["key 1", "key 2", "key 3"]);
});

test("Changes can be requested, and drafts denied and restored", { settings, profiles }, async (app) => {
	const ai = await app.connectAi();
	const { draft } = await submit(ai, "Buttons", [{ slot: "key 3", action: ECHO }]);
	await app.click("Assistant");
	await app.click("Ask for changes");
	await app.type("#popups textarea", "Only one key");
	await app.click("Save and copy");
	await until("the assistant can read the request", async () => (await ai.use("get_draft", { draft })).user_wants == "Only one key");

	await app.click("No thanks");
	await app.sees("You said no to this");
	await assert.rejects(ai.use("edit_draft", { draft, profile: "Default", keys: [{ slot: "key 3", clear: true }] }), /was denied/);
	await app.click("Show it again");
	await until("the draft is open again", () =>
		ai.use("submit_draft", { draft, summary: "Again" }).then(
			() => true,
			() => false,
		),
	);
});

test("Claude Desktop is connected without touching the rest of its configuration", { settings, profiles }, async (app) => {
	const file = `${app.home}/.config/Claude/claude_desktop_config.json`;
	Deno.mkdirSync(`${app.home}/.config/Claude`);
	Deno.writeTextFileSync(file, '\ufeff{"mcpServers":{"Other":{"command":"other"}},"theme":"dark"}');
	const read = () => JSON.parse(Deno.readTextFileSync(file).replace("\ufeff", ""));

	await app.click("Assistant");
	await app.click("Connect");
	const { command, args } = await until("the entry is added", () => read().mcpServers.OpenDeck);
	assert.equal(read().theme, "dark");
	assert.deepEqual(read().mcpServers.Other, { command: "other" });

	const ai = new AiApp(command, args);
	await ai.request("initialize");
	assert.equal((await shown(ai)).name, "Test Deck");
	await ai.close();

	await app.click("Disconnect");
	await until("the entry is removed", () => !read().mcpServers.OpenDeck);
	assert.deepEqual(read(), { mcpServers: { Other: { command: "other" } }, theme: "dark" });
});

test("A draft that is open on the deck is still there after a restart", { settings, profiles }, async (app) => {
	const ai = await app.connectAi();
	await submit(ai, "Restart", [{ slot: "key 3", action: OPEN_URL }]);
	await app.click("Assistant");
	await app.click("Try it on the deck");
	await app.sees("This is a draft");

	await app.stop();
	await assert.rejects(ai.use("get_decks"), /not running/);
	await app.start();
	await app.sees("This is a draft");
	await app.click("Done trying");
	await until("the normal profile is open", async () => (await shown(ai)).shown == "Default");
});
