<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { initPortBase } from "$lib/ports";
	import { inspectedParentAction } from "$lib/propertyInspector";
	import { deviceSelector, profileManager } from "$lib/singletons";

	import AssistantView from "../components/AssistantView.svelte";
	import DeviceSelector from "../components/DeviceSelector.svelte";
	import DeviceView from "../components/DeviceView.svelte";
	import DraftBanner from "../components/DraftBanner.svelte";
	import JumpTo from "../components/JumpTo.svelte";
	import KeyPanel from "../components/KeyPanel.svelte";
	import OverviewView from "../components/OverviewView.svelte";
	import NoDevicesDetected from "../components/NoDevicesDetected.svelte";
	import ParentActionView from "../components/ParentActionView.svelte";
	import PluginManager from "../components/PluginManager.svelte";
	import ProfileHeader from "../components/ProfileHeader.svelte";
	import ProfileManager from "../components/ProfileManager.svelte";
	import SettingsView from "../components/SettingsView.svelte";

	import { assistant, findDraft } from "$lib/assistant";
	import { automaticColours, chosenColours, groupColour, type GroupColours } from "$lib/profileColours";
	import { findProfileIcons } from "$lib/profileIcons";
	import { profilePreviews } from "$lib/profilePreviews";
	import { type View, view } from "$lib/view";
	import { t } from "$lib/i18n";
	import type { ProfileSection } from "$lib/profileNames";

	let devices: { [id: string]: DeviceInfo } = {};
	let selectedDevice: string;
	let selectedProfiles: { [id: string]: Profile } = {};
	let sections: ProfileSection[] = [];
	let automatic: GroupColours = {};

	let deviceViews: { [id: string]: DeviceView } = {};
	let parentActionView: ParentActionView | undefined;

	$: device = devices[selectedDevice];
	$: hasDevice = device != undefined;

	$: groups = sections.flatMap((section) => section.groups);
	$: icons = findProfileIcons($profilePreviews[selectedDevice]);
	$: automaticColours(groups, icons).then((names) => (automatic = names));
	$: opened = findDraft($assistant, selectedProfiles[selectedDevice]?.id);
	$: colours = { ...automatic, ...$chosenColours[selectedDevice] };
	$: currentGroup = groups.find(({ pages }) => pages.some(({ id }) => id == (opened?.profile.target ?? selectedProfiles[selectedDevice]?.id)));
	$: colour = groupColour(colours, currentGroup);

	$: waiting = $assistant.drafts.filter(({ status }) => status == "ready").length;
	$: views = [
		{ id: "deck", label: $t("view.deck") },
		{ id: "overview", label: $t("view.overview") },
		{ id: "discover", label: $t("view.discover") },
		{ id: "assistant", label: $t("view.assistant") },
	] satisfies { id: View; label: string }[];

	function addAction({ detail }: CustomEvent<{ action: Action; destination: Context | null }>) {
		if ($inspectedParentAction) parentActionView?.addAction(detail.action);
		else if (detail.destination) deviceViews[selectedDevice]?.addAction(detail.action, detail.destination);
	}

	initPortBase();
</script>

<svelte:window on:dragover={(event) => event.preventDefault()} on:drop={(event) => event.preventDefault()} />

<div class="flex flex-col gap-3 h-screen p-3 bg-neutral-950" style:--stage={colour.stage} style:--accent={colour.accent}>
	<header class="flex flex-row shrink-0 items-center gap-3">
		<nav class="flex flex-row shrink-0 items-center gap-1 h-12 p-1 font-semibold bg-neutral-900 rounded-2xl" aria-label={$t("view.label")}>
			{#each views as { id, label }}
				<button
					class="h-10 px-3.5 rounded-xl transition-colors {$view == id ? 'bg-neutral-200 text-neutral-800' : 'text-neutral-200 hover:bg-neutral-700'}"
					on:click={() => ($view = id)}
					aria-current={$view == id ? "page" : undefined}
				>
					{label}
					{#if id == "assistant" && waiting > 0}
						<span class="inline-grid place-items-center min-w-5 h-5 ml-1 px-1.5 text-xs font-bold bg-(--accent) text-neutral-800 rounded-full">{waiting}</span>
					{/if}
				</button>
			{/each}
		</nav>
		<div class="flex shrink-0 items-center h-12 px-4 bg-neutral-900 rounded-2xl" class:hidden={!hasDevice}>
			<DeviceSelector bind:devices bind:value={selectedDevice} bind:selectedProfiles bind:this={$deviceSelector} />
		</div>
		{#if hasDevice}
			<JumpTo {device} {sections} />
		{:else}
			<div class="grow"></div>
		{/if}
		<div class="flex flex-row shrink-0 items-center gap-1 h-12 px-1 bg-neutral-900 rounded-2xl">
			<SettingsView />
		</div>
	</header>

	<main class="flex flex-col grow min-h-0 overflow-hidden rounded-[1.75rem] {$view == 'deck' || $view == 'assistant' ? 'stage' : 'bg-neutral-800'}">
		<PluginManager />
		{#if $view == "overview" && hasDevice && selectedProfiles[selectedDevice]}
			<OverviewView {device} {sections} {colours} selected={selectedProfiles[selectedDevice].id} />
		{/if}

		{#if $view == "assistant"}
			<AssistantView {devices} bind:selectedDevice selectedProfile={selectedProfiles[selectedDevice]?.id} />
		{/if}

		<div class="flex flex-row grow min-h-0 gap-4 p-5 pb-2" class:hidden={$view != "deck" && !($view == "overview" && !hasDevice)}>
			<div class="flex flex-col grow min-w-0 min-h-0">
				{#if hasDevice && selectedProfiles[selectedDevice]}
					{#if opened}
						<DraftBanner draft={opened.draft} target={opened.profile.target} />
					{/if}
					<div class:hidden={$inspectedParentAction}>
						<ProfileHeader draft={opened?.draft} {device} profile={selectedProfiles[selectedDevice]} {sections} {colours} />
					</div>
					{#if $inspectedParentAction}
						<ParentActionView bind:profile={selectedProfiles[selectedDevice]} bind:this={parentActionView} />
					{/if}
				{/if}
				{#each Object.entries(devices) as [id, device] (id)}
					{#if device && selectedProfiles[id]}
						<DeviceView bind:device bind:profile={selectedProfiles[id]} bind:selectedDevice bind:this={deviceViews[id]} />
					{/if}
				{/each}
				{#if Object.keys(devices).length == 0}
					<NoDevicesDetected />
				{/if}
			</div>

			<KeyPanel {device} {devices} bind:profile={selectedProfiles[selectedDevice]} on:add={addAction} />
		</div>

		{#key selectedDevice}
			{#if hasDevice}
				<div class:hidden={$view != "deck"}>
					<ProfileManager bind:device={devices[selectedDevice]} bind:profile={selectedProfiles[selectedDevice]} bind:sections bind:this={$profileManager} />
				</div>
			{/if}
		{/key}
	</main>

	<div id="popups" class="absolute"></div>
</div>
