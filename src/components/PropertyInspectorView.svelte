<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { listenWhileMounted } from "$lib/events";
	import { t } from "$lib/i18n";
	import { parseContext, slotsOf } from "$lib/keyPanel";
	import { getWebserverUrl, getWebSocketPort } from "$lib/ports";
	import { inspectedInstance, profileRevision } from "$lib/propertyInspector";

	import { invoke } from "@tauri-apps/api/core";

	export let device: DeviceInfo;
	export let profile: Profile;

	let iframes: { [context: string]: HTMLIFrameElement } = {};
	/** Property inspectors that have opened a window of their own, which is shown on top of everything else. The last one is in front. */
	let popups: string[] = [];

	const nonNull = <T,>(o: T | null): o is T => o != null;
	$: instances = [...profile.keys, ...profile.sliders, ...profile.infobars]
		.filter(nonNull)
		.flatMap((instance) => [instance, ...(instance.children ?? [])])
		.filter(({ action }) => action.property_inspector);

	const post = (context: string, event: string, payload?: unknown) => iframes[context]?.contentWindow?.postMessage({ event, payload }, getWebserverUrl());

	/** Reads an instance again, as plugins and property inspectors change settings without the UI being told. */
	async function readInstance(inspected: string): Promise<ActionInstance | undefined> {
		const { context } = parseContext(inspected);
		const current: Profile = await invoke("get_profile", { device: context.device, id: context.profile });
		const parent = slotsOf(current, context.controller)[context.position];
		return [parent, ...(parent?.children ?? [])].find((instance) => instance?.context == inspected) ?? undefined;
	}

	async function connect(inspected: string) {
		const instance = await readInstance(inspected);
		if (!instance) return;
		const { context, index } = parseContext(inspected);
		const info = await invoke("make_info", { plugin: instance.action.plugin });
		const columns = context.controller == "Encoder" ? device.encoders : device.columns;

		post(inspected, "connect", [
			getWebSocketPort(),
			inspected,
			"registerPropertyInspector",
			JSON.stringify(info),
			JSON.stringify({
				action: instance.action.uuid,
				context: inspected,
				device: context.device,
				payload: {
					settings: instance.settings,
					coordinates: { row: Math.floor(context.position / columns), column: context.position % columns },
					controller: context.controller,
					state: instance.current_state,
					isInMultiAction: index != 0,
				},
			}),
		]);
	}

	function closePopup(context: string) {
		popups = popups.filter((other) => other != context);
		post(context, "windowClosed");
	}

	/** Sends a request for a property inspector, as its own ones are blocked if the server does not expect them. */
	async function forwardFetch({ context, id, args }: { context: string; id: number; args: Parameters<typeof fetch> }) {
		try {
			// @ts-expect-error
			const response: Response = await window.fetchCORS(...args);
			const { url, status, statusText } = response;
			const headers = [...response.headers.entries()];
			// Some statuses, such as 204, must not have a body.
			const body = response.body ? new Uint8Array(await response.arrayBuffer()) : null;
			post(context, "fetchResponse", { id, response: { url, status, statusText, headers, body } });
		} catch (error) {
			post(context, "fetchError", { id, error });
		}
	}

	function handleMessage({ data }: MessageEvent) {
		switch (data?.event) {
			case "windowOpened":
				if (iframes[data.payload]) popups = [...popups.filter((other) => other != data.payload), data.payload];
				break;
			case "windowClosed":
				closePopup(data.payload);
				break;
			case "openUrl":
				invoke("open_url", { url: data.payload });
				break;
			case "fetch":
				forwardFetch(data.payload);
				break;
		}
	}

	listenWhileMounted<string>("plugin_reloaded", (plugin) => {
		for (const { action, context } of instances) {
			if (action.plugin != plugin || !iframes[context]) continue;
			iframes[context].src += "";
			if ($inspectedInstance == context) invoke("switch_property_inspector", { new: context });
		}
	});
</script>

<svelte:window
	on:message={handleMessage}
	on:keydown={(event) => {
		if (event.key != "Escape" || event.defaultPrevented || !popups.length) return;
		event.preventDefault();
		closePopup(popups[popups.length - 1]);
	}}
/>

<div class="bg-neutral-900 {popups.length ? 'absolute inset-0 z-20' : 'grow min-h-0 overflow-auto'}">
	{#if popups.length}
		<button
			on:click={() => closePopup(popups[popups.length - 1])}
			class="absolute top-2 right-2 text-2xl text-neutral-300 font-bold"
			aria-label={$t("settings.close")}
		>
			✕
		</button>
	{:else if !instances.some(({ context }) => context == $inspectedInstance)}
		<div class="flex justify-center items-center h-full px-6 text-center text-neutral-400">
			{$inspectedInstance ? $t("key_panel.no_settings") : $t("key_panel.none.hint")}
		</div>
	{/if}
	{#key $profileRevision}
		{#each instances as { context, action } (context)}
			{@const isPopup = popups.includes(context)}
			<iframe
				title={$t("property_inspector.title")}
				class={isPopup ? "absolute inset-9 w-[calc(100%-4.5rem)] h-[calc(100%-4.5rem)]" : "w-full h-full"}
				class:hidden={popups.length ? context != popups[popups.length - 1] : context != $inspectedInstance}
				src={getWebserverUrl(action.property_inspector + "|opendeck_property_inspector")}
				name={context}
				bind:this={iframes[context]}
				on:load={() => connect(context)}
			/>
		{/each}
	{/key}
</div>
