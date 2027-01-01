import type { Context } from "./Context.ts";
import type { DeviceInfo } from "./DeviceInfo.ts";

export type Slot = Pick<Context, "controller" | "position">;

const slots = (controller: string, count: number, first = 0): Slot[] => Array.from({ length: count }, (_, i) => ({ controller, position: first + i }));

/** The slots of a device, in the rows that they are arranged in. Rows that a device does not have are empty. */
export function deckLayout(device: DeviceInfo): { keys: Slot[][]; encoders: Slot[]; bottom: Slot[] } {
	const keys = Array.from({ length: device.rows }, (_, row) => slots("Keypad", device.columns, row * device.columns));
	// Touch points are counted after the keys. On the Stream Deck Neo, the infobar sits between the two of them.
	const touchPoints = slots("Keypad", device.touchpoints, device.rows * device.columns);
	return {
		keys,
		encoders: slots("Encoder", device.encoders),
		bottom: [...touchPoints.slice(0, 1), ...slots("Infobar", device.infobars), ...touchPoints.slice(1)],
	};
}
