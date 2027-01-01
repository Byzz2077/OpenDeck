import type { DeviceInfo } from "./DeviceInfo.ts";

import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";

let fitted: string | undefined;

/** Makes sure that the window has enough space for a device. A window that the user has made larger keeps its size. */
export async function fitWindow({ rows, columns, encoders, touchpoints }: DeviceInfo, hasTitleBarInside: boolean) {
	const effectiveColumns = Math.min(Math.max(columns, encoders, touchpoints), 8);
	const effectiveRows = Math.min(rows + Math.min(encoders, 1) + Math.min(touchpoints, 1), 4);
	const width = Math.min(effectiveColumns * 132 + 620, screen.availWidth);
	const height = Math.min(effectiveRows * 132 + 370 + (hasTitleBarInside ? 28 : 0), screen.availHeight);

	// Called each time something about the devices changes, which is usually not their size.
	const size = `${width}x${height}`;
	if (size == fitted) return;
	fitted = size;

	const current = getCurrentWindow();
	await current.setMinSize(new LogicalSize(width, height));
	if (innerWidth < width || innerHeight < height) await current.setSize(new LogicalSize(Math.max(innerWidth, width), Math.max(innerHeight, height)));
}
