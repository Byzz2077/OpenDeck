/// <reference lib="deno.ns" />

import assert from "node:assert/strict";
import { deckLayout } from "../src/lib/deckLayout.ts";
import type { DeviceInfo } from "../src/lib/DeviceInfo.ts";

const layout = (device: Partial<DeviceInfo>) => {
	const { keys, encoders, bottom } = deckLayout({ id: "", name: "", rows: 0, columns: 0, encoders: 0, touchpoints: 0, infobars: 0, type: 0, ...device });
	const names = (slots: typeof encoders) => slots.map(({ controller, position }) => `${controller}.${position}`);
	return { keys: keys.map(names), encoders: names(encoders), bottom: names(bottom) };
};

Deno.test("Keys are counted row by row", () => {
	assert.deepEqual(layout({ rows: 2, columns: 3 }), {
		keys: [
			["Keypad.0", "Keypad.1", "Keypad.2"],
			["Keypad.3", "Keypad.4", "Keypad.5"],
		],
		encoders: [],
		bottom: [],
	});
});

Deno.test("The infobar sits between the touch points, which are counted after the keys", () => {
	assert.deepEqual(layout({ rows: 2, columns: 4, touchpoints: 2, infobars: 1 }).bottom, ["Keypad.8", "Infobar.0", "Keypad.9"]);
	assert.deepEqual(layout({ rows: 2, columns: 4, touchpoints: 2 }).bottom, ["Keypad.8", "Keypad.9"]);
});

Deno.test("Devices can have nothing but dials", () => {
	assert.deepEqual(layout({ encoders: 2 }), { keys: [], encoders: ["Encoder.0", "Encoder.1"], bottom: [] });
});
