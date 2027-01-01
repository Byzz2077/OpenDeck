<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import { t } from "$lib/i18n";
	import { startDevice } from "$lib/openProfiles";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";

	export let devices: { [id: string]: DeviceInfo } = {};
	export let value: string;

	let registered: string[] = [];
	$: {
		if (!value || !devices[value]) value = Object.keys(devices).sort()[0];
		registered = registered.filter((id) => devices[id]);
		for (const id of Object.keys(devices)) {
			if (registered.includes(id)) continue;
			registered.push(id);
			startDevice(id);
		}
	}

	export function reloadProfiles() {
		registered = [];
	}

	let gotEvent = false;
	listen("devices", ({ payload }: { payload: { [id: string]: DeviceInfo } }) => {
		gotEvent = true;
		devices = payload;
	}).then(async () => {
		const current: { [id: string]: DeviceInfo } = await invoke("get_devices");
		if (!gotEvent) devices = current;
	});

	let buildInfo: string;
	(async () => (buildInfo = await invoke("get_build_info")))();
	const window = getCurrentWindow();

	$: {
		if (devices[value]) {
			const effectiveCols = Math.min(Math.max(devices[value].columns, devices[value].encoders, devices[value].touchpoints), 8);
			const effectiveRows = Math.min(devices[value].rows + Math.min(devices[value].encoders, 1) + Math.min(devices[value].touchpoints, 1), 4);
			const idealWidth = effectiveCols * 132 + 620;
			const idealHeight = effectiveRows * 132 + 370 + (buildInfo?.split("</summary>")[0]?.includes("darwin") ? 28 : 0);
			(async () => {
				const width = Math.min(idealWidth, screen.availWidth);
				const height = Math.min(idealHeight, screen.availHeight);
				await window.setMinSize(new LogicalSize(width, height));
				await window.setSize(new LogicalSize(width, height));
			})();
		}
	}

	let measure: HTMLSpanElement;
	let selectWidth = 0;
	$: if (value && measure && devices[value]) {
		measure.textContent = devices[value].name;
		selectWidth = measure.offsetWidth + 20;
	}
</script>

{#if Object.keys(devices).length > 0}
	<div class="select-device-wrapper">
		<span bind:this={measure} class="invisible fixed whitespace-pre pointer-events-none font-semibold" aria-hidden="true"></span>
		<select bind:value style:width="{selectWidth}px" aria-label={$t("device_selector.device")}>
			<option value="" disabled selected>{$t("device_selector.choose_device")}</option>

			{#each Object.entries(devices).sort() as [id, device]}
				<option value={id}>{device.name}</option>
			{/each}
		</select>
	</div>
{/if}
