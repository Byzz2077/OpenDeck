<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileSection } from "$lib/profileNames";

	import Pencil from "phosphor-svelte/lib/Pencil";
	import ProfilesEditor from "./ProfilesEditor.svelte";
	import ProfileTabs from "./ProfileTabs.svelte";

	import { t } from "$lib/i18n";

	export let device: DeviceInfo;
	export let sections: ProfileSection[];

	let editing = false;
</script>

<div class="flex flex-row shrink-0 gap-2 pl-5">
	<button
		class="flex shrink-0 self-center justify-center items-center w-12 h-12 mt-2 mb-4 text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-2xl"
		on:click={() => (editing = true)}
		title={$t("profile_manager.edit")}
		aria-label={$t("profile_manager.edit")}
	>
		<Pencil size="20" />
	</button>

	<!-- The space for the scrollbar is always reserved, so the bar keeps its height when it appears. -->
	<nav
		class="flex flex-row grow items-center gap-2 min-w-0 pt-2 pb-1.5 pr-5 overflow-x-scroll"
		aria-label={$t("profile_manager.label")}
		on:wheel={(event) => {
			if (!event.deltaX) event.currentTarget.scrollLeft += event.deltaY;
		}}
	>
		{#each sections as { folder, groups } (folder)}
			{#if folder}
				<h2 class="shrink-0 pl-2 text-sm font-medium text-neutral-300">{folder}</h2>
			{/if}
			<ProfileTabs {device} {groups} />
		{/each}
	</nav>
</div>

<ProfilesEditor {device} {sections} show={editing} on:close={() => (editing = false)} />
