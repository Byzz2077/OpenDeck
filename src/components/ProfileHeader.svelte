<script lang="ts">
	import type { Draft } from "$lib/assistant";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";
	import type { ProfileSection } from "$lib/profileNames";

	import Minus from "phosphor-svelte/lib/Minus";
	import Palette from "phosphor-svelte/lib/Palette";
	import Pencil from "phosphor-svelte/lib/PencilSimple";
	import Plus from "phosphor-svelte/lib/Plus";
	import PagesEditor from "./PagesEditor.svelte";

	import { t } from "$lib/i18n";
	import { chooseColour, type GroupColours, PROFILE_COLOURS } from "$lib/profileColours";
	import { createPageSorter } from "$lib/pageSorter";
	import { changeProfiles, type ProfileChange, profileLists } from "$lib/profileLists";
	import { fullName, profileName } from "$lib/profileNames";
	import { profileManager } from "$lib/singletons";
	import { deckScale, MAX_DECK_SCALE, MIN_DECK_SCALE, resizeDeck } from "$lib/view";

	import { message } from "@tauri-apps/plugin-dialog";
	import { flip } from "svelte/animate";

	export let device: DeviceInfo;
	export let profile: Profile;
	export let sections: ProfileSection[];
	export let colours: GroupColours;
	/** The draft that the profile belongs to. */
	export let draft: Draft | undefined;

	let choosing = false;
	let editingPages = false;
	let pagesButton: HTMLButtonElement;

	$: target = draft?.profiles.find(({ id }) => id == profile.id)?.target ?? profile.id;
	$: groups = sections.flatMap((section) => section.groups);
	$: group = groups.find(({ pages }) => pages.some(({ id }) => id == target));

	// Pages of one set share the colour of the first page.
	$: colourKey = group?.pages[0].id ?? target;
	$: colourName = colours[colourKey];

	async function change(change: ProfileChange): Promise<string | undefined> {
		try {
			return await changeProfiles(device.id, change);
		} catch (error: any) {
			message(String(error?.message ?? error), { title: $t("profile_manager.failed"), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function rename(input: HTMLInputElement) {
		const name = input.value.trim();
		if (group && name && name != group.name) {
			// It stays in its folder, unless another one is given.
			await change({ type: "rename", id: target, name: name.includes("/") ? name : fullName({ folder: group.folder, name }) });
		}
		input.value = group?.name ?? "";
	}

	async function addPage() {
		const id = await change({ type: "add_page", id: target });
		if (id) await $profileManager?.setProfile(id);
	}

	const { order, dragged, sortable } = createPageSorter((pages) => change({ type: "sort_pages", pages }));
	$: if (!$dragged) $order = group?.pages.map(({ id }) => id) ?? [];
	$: pageOf = (id: string) => group?.pages.find((page) => page.id == id);
</script>

<div class="relative flex flex-row flex-wrap items-center gap-x-4 gap-y-2 min-h-12 pl-3">
	{#if draft || !group}
		<h1 class="min-w-0 truncate font-bold text-4xl tracking-tight text-neutral-200">{profileName(target, $profileLists[device.id])}</h1>
	{:else}
		{#key colourKey}
			<h1 class="min-w-0 -ml-2.5">
				<input
					value={group.name}
					on:change={(event) => rename(event.currentTarget)}
					on:keydown={(event) => {
						if (event.key == "Escape") event.currentTarget.value = group?.name ?? "";
						if (event.key == "Enter" || event.key == "Escape") event.currentTarget.blur();
					}}
					class="field-sizing-content max-w-full px-2.5 py-0.5 font-bold text-4xl tracking-tight text-neutral-200 hover:bg-black/20 focus:bg-black/35 transition-colors rounded-2xl text-ellipsis"
					spellcheck="false"
					title={$t("profile_manager.rename")}
					aria-label={$t("profile_manager.create.label")}
				/>
			</h1>
		{/key}
	{/if}

	{#if draft && draft.profiles.length > 1}
		<div class="flex flex-row flex-wrap gap-1.5" role="group">
			{#each draft.profiles.filter((other) => other.target != target) as { id, target: name } (id)}
				<button
					class="h-10 px-4 font-semibold text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-full"
					on:click={() => $profileManager?.setProfile(id)}
				>
					{profileName(name, $profileLists[device.id])}
				</button>
			{/each}
		</div>
	{:else if !draft && group}
		<div class="flex flex-row flex-wrap gap-1.5">
			{#if group.pages.length > 1}
				<div use:sortable class="relative flex flex-row flex-wrap gap-1.5" role="group" aria-label={$t("pages.label")}>
					{#each $order as id, index (id)}
						<!-- While a page is dragged, it keeps its number. -->
						{@const number = $dragged ? pageOf(id)?.number : index + 1}
						{@const title = pageOf(id)?.title}
						<button
							animate:flip={{ duration: 160 }}
							class="w-10 h-10 font-bold rounded-full touch-none transition-colors {$dragged ? 'cursor-grabbing' : ''} {$dragged == id
								? 'relative z-10 scale-110 shadow-lg'
								: ''} {id == profile.id ? 'bg-(--accent) text-neutral-800' : 'bg-black/35 hover:bg-black/50 text-neutral-200'}"
							data-page={id}
							data-drag
							on:click={() => $profileManager?.setProfile(id)}
							title={title || $t("pages.n", { n: index + 1 })}
							aria-label={$t("pages.n", { n: index + 1 }) + (title ? `, ${title}` : "")}
							aria-pressed={id == profile.id}
						>
							{number}
						</button>
					{/each}
				</div>
			{/if}
			<button
				class="flex justify-center items-center w-10 h-10 text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-full"
				on:click={addPage}
				title={$t("pages.add")}
				aria-label={$t("pages.add")}
			>
				<Plus size="18" weight="bold" />
			</button>
			<button
				bind:this={pagesButton}
				class="flex justify-center items-center w-10 h-10 rounded-full transition-colors {editingPages
					? 'bg-neutral-900 text-neutral-200'
					: 'bg-black/35 hover:bg-black/50 text-neutral-200'}"
				on:click={() => (editingPages = !editingPages)}
				title={$t("pages.edit")}
				aria-label={$t("pages.edit")}
				aria-expanded={editingPages}
			>
				<Pencil size="18" weight="bold" />
			</button>
		</div>
	{/if}

	<div class="flex flex-row items-center gap-2">
		<button
			class="flex justify-center items-center w-10 h-10 text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-full"
			on:click={() => (choosing = !choosing)}
			title={$t("profile_colour.choose")}
			aria-label={$t("profile_colour.choose")}
			aria-expanded={choosing}
		>
			<Palette size="20" />
		</button>
		{#if choosing}
			{#each Object.entries(PROFILE_COLOURS) as [name, { accent }], i (name)}
				<button
					class="w-7 h-7 rounded-full transition-transform hover:scale-110"
					class:ring-2={name == colourName}
					class:ring-offset-2={name == colourName}
					class:ring-white={name == colourName}
					class:ring-offset-(--stage)={name == colourName}
					style:background={accent}
					on:click={() => {
						chooseColour(device.id, colourKey, name);
						choosing = false;
					}}
					aria-label={$t("profile_colour.n", { n: i + 1 })}
					aria-pressed={name == colourName}
				></button>
			{/each}
		{/if}
	</div>

	<div class="flex flex-row items-center ml-auto text-neutral-200 bg-black/35 rounded-full" role="group" aria-label={$t("deck_size.label")}>
		<button
			class="flex justify-center items-center w-10 h-10 hover:bg-black/35 disabled:opacity-40 transition-colors rounded-full"
			on:click={() => resizeDeck(-0.05)}
			disabled={$deckScale <= MIN_DECK_SCALE}
			title={$t("deck_size.decrease")}
			aria-label={$t("deck_size.decrease")}
		>
			<Minus size="16" weight="bold" />
		</button>
		<button
			class="flex justify-center items-center w-10 h-10 hover:bg-black/35 disabled:opacity-40 transition-colors rounded-full"
			on:click={() => resizeDeck(0.05)}
			disabled={$deckScale >= MAX_DECK_SCALE}
			title={$t("deck_size.increase")}
			aria-label={$t("deck_size.increase")}
		>
			<Plus size="16" weight="bold" />
		</button>
	</div>

	{#if editingPages && group && !draft}
		<PagesEditor {device} {group} {groups} {colours} current={profile.id} opener={pagesButton} {change} {addPage} on:close={() => (editingPages = false)} />
	{/if}
</div>
