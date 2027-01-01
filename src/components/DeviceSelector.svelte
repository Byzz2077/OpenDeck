<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import { isMac } from "$lib/buildInfo";
	import { t } from "$lib/i18n";
	import { startDevice } from "$lib/openProfiles";
	import { fitWindow } from "$lib/window";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";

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

	$: if (devices[value]) fitWindow(devices[value], $isMac);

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
