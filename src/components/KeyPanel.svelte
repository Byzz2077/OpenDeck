<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import CaretLeft from "phosphor-svelte/lib/CaretLeft";
	import ActionList from "./ActionList.svelte";
	import ProfileSwitchEditor from "./ProfileSwitchEditor.svelte";
	import PropertyInspectorView from "./PropertyInspectorView.svelte";

	import { t } from "$lib/i18n";
	import { actionCategories, describeSlot, keyPanelMode, LOOK_TARGET, parseContext, slotsOf } from "$lib/keyPanel";
	import { NEXT_PAGE, PREVIOUS_PAGE, PROFILE_SWITCH } from "$lib/profileLinks";
	import { inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { getImage } from "$lib/rendererHelper";
	import { localisations } from "$lib/settings";
	import { actionList } from "$lib/singletons";

	import { createEventDispatcher } from "svelte";

	export let device: DeviceInfo | undefined;
	export let devices: { [id: string]: DeviceInfo };
	export let profile: Profile | undefined;

	const dispatch = createEventDispatcher<{ add: { action: Action; destination: Context | null } }>();

	$: inspected = $inspectedInstance ?? $inspectedParentAction;
	$: selected = inspected ? parseContext(inspected) : null;
	$: slot = selected && profile ? (slotsOf(profile, selected.context.controller)[selected.context.position] ?? null) : null;
	$: child = slot?.children?.find(({ context }) => context == inspected) ?? null;
	let instance: ActionInstance | null;
	$: instance = child ?? slot;

	$: isParent = instance?.children != undefined;
	$: addingSteps = $inspectedParentAction != null && child == null;
	$: adding = !instance || addingSteps || $keyPanelMode == "change";
	$: isSupported = (action: Action) => {
		if (!addingSteps) return !selected || action.controllers.includes(selected.context.controller);
		if (slot?.action.uuid == "opendeck.multiaction") return action.supported_in_multi_actions;
		return action.uuid != "opendeck.multiaction" && action.uuid != "opendeck.toggleaction";
	};
	$: editingLook = !adding && !child && ($keyPanelMode == "text" || $keyPanelMode == "picture");

	$: place = selected && device ? describeSlot(selected.context, device, $t) : "";
	$: name = instance ? ($localisations?.[instance.action.plugin]?.[instance.action.uuid]?.Name ?? instance.action.name) : "";
	$: category = instance ? ($actionCategories[instance.action.uuid] ?? "") : "";
	// Every other action is edited in the property inspector of its plugin.
	$: ownEditor = [PROFILE_SWITCH, PREVIOUS_PAGE, NEXT_PAGE].includes(instance?.action.uuid ?? "");
</script>

<section class="flex flex-col shrink-0 gap-4 w-[23rem] p-4 bg-neutral-900 rounded-3xl shadow-2xl" aria-label={$t("key_panel.label")}>
	<!-- The selected key fills this in, as it has the latest state of its instance. -->
	<div id={LOOK_TARGET} class="flex flex-col {editingLook ? 'grow min-h-0' : 'shrink-0'}" class:hidden={!slot || child || $keyPanelMode == "change"}></div>

	{#if adding}
		<div class="flex flex-row shrink-0 items-center gap-3 px-1">
			{#if instance && !addingSteps}
				<button
					class="shrink-0 p-2.5 text-neutral-200 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-full"
					on:click={() => ($keyPanelMode = "settings")}
					title={$t("key_panel.back")}
					aria-label={$t("key_panel.back")}
				>
					<CaretLeft size="18" weight="bold" />
				</button>
			{/if}
			<div class="grow min-w-0">
				<h2 class="font-semibold text-lg leading-tight text-neutral-200">
					{addingSteps ? $t("key_panel.add_step") : selected ? $t("key_panel.add") : $t("key_panel.none")}
				</h2>
				{#if !addingSteps}
					<p class="text-sm text-neutral-400">{instance ? $t("key_panel.change.hint") : selected ? place : $t("key_panel.none.hint")}</p>
				{/if}
			</div>
		</div>
	{:else if instance && !editingLook}
		<div class="flex flex-row shrink-0 items-center gap-3 min-h-11 pl-0.5">
			{#if child}
				<img src={getImage(child.action.icon, undefined)} alt="" class="shrink-0 w-12 h-12 object-cover bg-key rounded-2xl" />
			{/if}
			<div class="grow min-w-0">
				<h2 class="font-semibold text-lg leading-tight text-neutral-200 line-clamp-2">{name}</h2>
				<p class="text-sm text-neutral-400 truncate">
					{child ? $t("key_panel.step", { n: (slot?.children?.indexOf(child) ?? 0) + 1 }) : category}
				</p>
			</div>
			{#if !child}
				<button
					class="shrink-0 h-10 px-4 text-sm font-semibold text-neutral-200 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-full"
					on:click={() => ($keyPanelMode = "change")}
				>
					{$t("key_panel.change")}
				</button>
			{/if}
		</div>
	{/if}

	<!-- These stay mounted, as property inspectors must keep running. -->
	<div class="flex flex-col grow min-h-0" class:hidden={adding || editingLook || isParent || ownEditor}>
		{#if device && profile}
			<PropertyInspectorView {device} {profile} />
		{/if}
	</div>
	<div class="flex flex-col grow min-h-0" class:hidden={!adding}>
		<ActionList bind:this={$actionList} {isSupported} on:add={({ detail }) => dispatch("add", { action: detail, destination: selected?.context ?? null })} />
	</div>

	{#if instance && device && !adding && !editingLook}
		{#if ownEditor}
			<div class="grow min-h-0 panel-scroll">
				<ProfileSwitchEditor bind:instance {device} {devices} />
			</div>
		{:else if isParent}
			<button class="popup-button" on:click={() => selected && ($inspectedParentAction = selected.context)}>{$t("key_panel.edit_steps")}</button>
		{/if}
	{/if}
</section>
