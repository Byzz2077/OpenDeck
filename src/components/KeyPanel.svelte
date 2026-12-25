<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Trash from "phosphor-svelte/lib/Trash";
	import ActionList from "./ActionList.svelte";
	import PropertyInspectorView from "./PropertyInspectorView.svelte";

	import { t } from "$lib/i18n";
	import { type KeyPanelTab, keyPanelTab, LOOK_TARGET, parseContext, slotsOf } from "$lib/keyPanel";
	import { inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { getImage } from "$lib/rendererHelper";
	import { localisations } from "$lib/settings";
	import { actionList } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { createEventDispatcher } from "svelte";

	export let device: DeviceInfo | undefined;
	export let profile: Profile | undefined;

	const dispatch = createEventDispatcher<{ add: { action: Action; destination: Context | null } }>();

	$: selected = $inspectedInstance ? parseContext($inspectedInstance) : null;
	$: slot = selected && profile ? (slotsOf(profile, selected.context.controller)[selected.context.position] ?? null) : null;
	$: instance = findInstance(slot, $inspectedInstance);
	function findInstance(slot: ActionInstance | null, inspected: string | Context | null): ActionInstance | null {
		if (typeof inspected != "string" || slot?.context == inspected) return slot;
		return slot?.children?.find(({ context }) => context == inspected) ?? null;
	}

	// Show the actions for an empty slot, and move away from them once something is selected.
	$: chooseTab($inspectedInstance, instance != null);
	function chooseTab(_: string | Context | null, filled: boolean) {
		if (!filled) $keyPanelTab = "add";
		else if ($keyPanelTab == "add") $keyPanelTab = "settings";
	}

	$: tabs = [
		{ id: "settings", label: $t("key_panel.settings"), disabled: !instance },
		// Children of multi and toggle actions have no appearance of their own.
		{ id: "look", label: $t("key_panel.look"), disabled: !instance || $inspectedParentAction != null },
		{ id: "add", label: $t("key_panel.add"), disabled: false },
	] satisfies { id: KeyPanelTab; label: string; disabled: boolean }[];

	$: place = selected && device ? describePlace(selected.context, device) : "";
	function describePlace({ controller, position }: Context, device: DeviceInfo): string {
		if (controller == "Encoder") return `${$t("device_view.encoder")} ${position + 1}`;
		if (controller == "Infobar") return "Infobar";
		const keys = device.rows * device.columns;
		if (position >= keys) return `${$t("device_view.touchpoint")} ${position - keys + 1}`;
		return `${$t("device_view.key")} ${position + 1}`;
	}

	$: name = instance ? ($localisations?.[instance.action.plugin]?.[instance.action.uuid]?.Name ?? instance.action.name) : "";

	async function remove() {
		if (!selected || !slot || !profile) return;
		await invoke("remove_instance", { context: slot.context });
		slotsOf(profile, selected.context.controller)[selected.context.position] = null;
		profile = profile;
		$inspectedInstance = selected.context;
	}
</script>

<section class="flex flex-col shrink-0 gap-4 w-[23rem] p-4 bg-neutral-900 rounded-3xl shadow-2xl" aria-label={$t("key_panel.settings")}>
	<div class="flex flex-row shrink-0 items-center gap-3 min-h-14">
		{#if instance}
			<img src={getImage(instance.action.icon, undefined)} alt="" class="shrink-0 w-14 h-14 object-cover bg-key rounded-2xl" />
			<div class="grow min-w-0">
				<h2 class="font-semibold text-lg leading-tight text-neutral-200 line-clamp-2">{name}</h2>
				<p class="text-sm text-neutral-400">{place}</p>
			</div>
			{#if !$inspectedParentAction}
				<button
					class="shrink-0 p-2.5 text-red-400 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-xl"
					on:click={remove}
					title={$t("key.delete")}
					aria-label={$t("key.delete")}
				>
					<Trash size="20" />
				</button>
			{/if}
		{:else}
			<div class="grow min-w-0">
				<h2 class="font-semibold text-lg leading-tight text-neutral-200">{selected ? place : $t("key_panel.none")}</h2>
				<p class="text-sm text-neutral-400">{selected ? $t("key_panel.empty.hint") : $t("key_panel.none.hint")}</p>
			</div>
		{/if}
	</div>

	<div class="flex flex-row shrink-0 gap-1 p-1 bg-neutral-700 rounded-2xl" role="group">
		{#each tabs as { id, label, disabled }}
			<button
				class="grow h-10 px-2 font-medium rounded-xl transition-colors disabled:opacity-40 disabled:cursor-default {$keyPanelTab == id
					? 'bg-neutral-200 text-neutral-800'
					: 'text-neutral-200'}"
				on:click={() => ($keyPanelTab = id)}
				aria-pressed={$keyPanelTab == id}
				{disabled}
			>
				{label}
			</button>
		{/each}
	</div>

	<!-- Every tab stays mounted, as property inspectors must keep running and the look editor is rendered by the selected key. -->
	<div class="flex flex-col grow min-h-0" class:hidden={$keyPanelTab != "settings"}>
		{#if device && profile}
			<PropertyInspectorView {device} {profile} />
		{/if}
	</div>
	<div id={LOOK_TARGET} class="grow min-h-0 overflow-auto" class:hidden={$keyPanelTab != "look"}></div>
	<div class="flex flex-col grow min-h-0" class:hidden={$keyPanelTab != "add"}>
		<ActionList
			bind:this={$actionList}
			on:add={({ detail }) => dispatch("add", { action: detail, destination: selected && !slot ? selected.context : null })}
		/>
	</div>
</section>
