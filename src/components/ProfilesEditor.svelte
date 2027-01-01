<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileSection } from "$lib/profileNames";

	import Browsers from "phosphor-svelte/lib/Browsers";
	import ApplicationProfiles from "./ApplicationProfiles.svelte";
	import Popup from "./Popup.svelte";
	import ProfileRows from "./ProfileRows.svelte";

	import { t } from "$lib/i18n";
	import { openProfile } from "$lib/openProfiles";
	import { changeProfiles } from "$lib/profileLists";

	import { createEventDispatcher } from "svelte";

	export let show: boolean;
	export let device: DeviceInfo;
	export let sections: ProfileSection[];

	const dispatch = createEventDispatcher<{ close: void }>();

	$: groups = sections.flatMap(({ groups }) => groups);

	let editingApplications = false;
	let nameInput: HTMLInputElement;

	async function create() {
		const name = nameInput.value.trim();
		if (!name) return;
		const id = await changeProfiles(device.id, { type: "create", name });
		if (!id) return;
		nameInput.value = "";
		dispatch("close");
		await openProfile(device.id, id);
	}
</script>

<Popup {show} title="{device.name} {$t('profile_manager.profiles')}" width="36rem" on:close>
	<form class="flex flex-row gap-2 mt-2 mb-3" on:submit|preventDefault={create}>
		<input
			bind:this={nameInput}
			class="grow min-w-0 h-11 px-4 text-neutral-200 bg-neutral-700 rounded-2xl"
			placeholder={$t("profile_manager.create.placeholder")}
			aria-label={$t("profile_manager.create.label")}
			spellcheck="false"
		/>
		<button class="h-11 px-5 font-semibold text-neutral-800 bg-(--accent) rounded-2xl">{$t("profile_manager.create")}</button>
		<button
			type="button"
			class="grid place-items-center w-11 h-11 text-neutral-200 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-2xl"
			on:click={() => (editingApplications = true)}
			title={$t("profile_manager.application_profiles")}
			aria-label={$t("profile_manager.application_profiles")}
		>
			<Browsers size={22} />
		</button>
	</form>

	<ul class="flex flex-col gap-1">
		{#each sections as section (section.folder)}
			{#if section.folder}
				<li><h4 class="px-3 pt-3 pb-1 text-sm font-semibold text-neutral-400">{section.folder}</h4></li>
			{/if}
			<li><ProfileRows {device} groups={section.groups} deletable={groups.length > 1} /></li>
		{/each}
	</ul>
</Popup>

<ApplicationProfiles {device} {sections} show={editingApplications} on:close={() => (editingApplications = false)} />
