<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import Copy from "phosphor-svelte/lib/Copy";
	import DotsSixVertical from "phosphor-svelte/lib/DotsSixVertical";
	import Pencil from "phosphor-svelte/lib/Pencil";
	import DeleteButton from "./DeleteButton.svelte";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { openIds, openProfile } from "$lib/openProfiles";
	import { changeProfiles, otherProfile, profileLists } from "$lib/profileLists";
	import { fullName, type ProfileGroup } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { createSorter } from "$lib/sorter";

	import { flip } from "svelte/animate";

	export let device: DeviceInfo;
	/** The profiles of one folder. */
	export let groups: ProfileGroup[];
	/** Whether there are other profiles, as the last one has to stay. */
	export let deletable: boolean;

	$: current = $openIds[device.id];

	const { order, dragged, sortable } = createSorter((profiles) => changeProfiles(device.id, { type: "sort_profiles", profiles }));
	$: if (!$dragged) $order = groups.map(({ pages }) => pages[0].id);
	$: sorted = $order.flatMap((id) => groups.find(({ pages }) => pages[0].id == id) ?? []);

	/** Deletes a profile with all of its pages. */
	async function deleteProfile({ pages }: ProfileGroup) {
		const ids = pages.map(({ id }) => id);
		const other = otherProfile($profileLists[device.id], ids);
		if (ids.includes(current) && other) await openProfile(device.id, other);
		await changeProfiles(device.id, { type: "delete", pages: ids });
	}

	/** The first page of the profile that is being renamed. */
	let renaming: string | null = null;
	let newName = "";

	async function rename(group: ProfileGroup) {
		const { id } = group.pages[0];
		// The field also loses the focus when it is closed.
		if (renaming != id) return;
		renaming = null;
		if (newName.trim() && newName != fullName(group)) await changeProfiles(device.id, { type: "rename", id, name: newName });
	}

	const focus = (input: HTMLInputElement) => input.select();
</script>

<ul use:sortable class="relative flex flex-col gap-1">
	{#each sorted as group (group.pages[0].id)}
		{@const id = group.pages[0].id}
		{@const active = group.pages.some((page) => page.id == current)}
		<li
			animate:flip={{ duration: 160 }}
			class="group flex flex-row items-center gap-3 p-2 pr-3 rounded-2xl {active ? 'bg-neutral-700' : 'hover:bg-neutral-700/50'} {$dragged == id
				? 'relative z-10 opacity-60'
				: ''}"
			data-item={id}
		>
			<span
				class="shrink-0 -mx-1 text-neutral-500 group-hover:text-neutral-300 touch-none {$dragged ? 'cursor-grabbing' : 'cursor-grab'}"
				class:invisible={groups.length < 2}
				title={$t("pages.sort")}
				data-drag
			>
				<DotsSixVertical size="20" weight="bold" />
			</span>
			<button
				class="shrink-0 rounded-xl touch-none"
				data-drag
				on:click={() => !active && openProfile(device.id, id)}
				aria-label={group.name}
				aria-pressed={active}
			>
				<ProfilePreview {device} profile={$profilePreviews[device.id]?.[active ? current : id]} cell={72 / device.columns} />
			</button>
			{#if renaming == id}
				<input
					use:focus
					bind:value={newName}
					class="grow min-w-0 h-9 px-3 text-neutral-200 bg-neutral-600 rounded-xl"
					placeholder={$t("profile_manager.create.placeholder")}
					aria-label={$t("profile_manager.create.label")}
					spellcheck="false"
					on:blur={() => rename(group)}
					on:keydown={(event) => {
						if (event.key == "Enter") rename(group);
						if (event.key != "Escape") return;
						event.stopPropagation();
						renaming = null;
					}}
				/>
			{:else}
				<button class="min-w-0 text-left font-semibold text-neutral-200 truncate" data-drag on:click={() => !active && openProfile(device.id, id)}
					>{group.name}</button
				>
				{#if group.pages.length > 1}
					<div class="flex flex-row flex-wrap gap-1" role="group" aria-label={$t("pages.label")}>
						{#each group.pages as page (page.id)}
							<button
								class="grid place-items-center min-w-7 h-7 text-xs font-bold rounded-full transition-colors {page.id == current
									? 'bg-(--accent) text-neutral-800'
									: 'bg-neutral-600 hover:bg-neutral-500 text-neutral-200'}"
								on:click={() => openProfile(device.id, page.id)}
								title={page.title || $t("pages.n", { n: page.number })}
								aria-label="{group.name}, {$t('pages.n', { n: page.number })}"
							>
								{page.number}
							</button>
						{/each}
					</div>
				{/if}
				<span class="grow"></span>
				<button
					class="shrink-0 grid place-items-center w-8 h-8 text-neutral-400 hover:text-neutral-200 rounded-full"
					on:click={() => {
						newName = fullName(group);
						renaming = id;
					}}
					title={$t("profile_manager.rename")}
					aria-label="{$t('profile_manager.rename')}: {group.name}"
				>
					<Pencil size="18" />
				</button>
				<button
					class="shrink-0 grid place-items-center w-8 h-8 text-neutral-400 hover:text-neutral-200 rounded-full"
					on:click={() => changeProfiles(device.id, { type: "duplicate", id, name: fullName(group) + $t("profile_manager.duplicate.suffix") })}
					title={$t("profile_manager.duplicate")}
					aria-label="{$t('profile_manager.duplicate')}: {group.name}"
				>
					<Copy size="18" />
				</button>
				<DeleteButton
					label="{$t('profile_manager.delete')}: {group.name}"
					disabled={!deletable}
					class="text-neutral-400 hover:text-neutral-200"
					on:delete={() => deleteProfile(group)}
				/>
			{/if}
		</li>
	{/each}
</ul>
