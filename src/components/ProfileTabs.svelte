<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileGroup } from "$lib/profileNames";

	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { openIds, openProfile } from "$lib/openProfiles";
	import { changeProfiles } from "$lib/profileLists";
	import { profilePreviews } from "$lib/profilePreviews";
	import { createSorter } from "$lib/sorter";

	import { flip } from "svelte/animate";

	export let device: DeviceInfo;
	/** The profiles of one folder. */
	export let groups: ProfileGroup[];

	$: current = $openIds[device.id];

	const { order, dragged, sortable } = createSorter((profiles) => changeProfiles(device.id, { type: "sort_profiles", profiles }));
	$: if (!$dragged) $order = groups.map(({ pages }) => pages[0].id);
	$: sorted = $order.flatMap((id) => groups.find(({ pages }) => pages[0].id == id) ?? []);
</script>

<div use:sortable class="relative flex flex-row shrink-0 gap-2 min-w-fit" style:flex-grow={groups.length}>
	{#each sorted as { name, pages } (pages[0].id)}
		{@const id = pages[0].id}
		{@const active = pages.some((page) => page.id == current)}
		<button
			animate:flip={{ duration: 160 }}
			class="flex flex-row flex-1 shrink-0 items-center gap-3 min-w-fit max-w-64 p-2 pr-3 text-left font-semibold rounded-2xl transition-transform {$dragged
				? 'cursor-grabbing'
				: 'hover:-translate-y-0.5 active:scale-95'} {$dragged == id ? 'z-10 shadow-lg' : ''} {active
				? 'bg-(--accent) text-neutral-800'
				: 'bg-black/35 text-neutral-200'}"
			data-item={id}
			data-drag
			on:click={() => !active && openProfile(device.id, id)}
			title={groups.length > 1 ? $t("pages.sort") : undefined}
			aria-current={active}
		>
			<ProfilePreview {device} profile={$profilePreviews[device.id]?.[active ? current : id]} />
			<span class="whitespace-nowrap">{name}</span>
		</button>
	{/each}
</div>
