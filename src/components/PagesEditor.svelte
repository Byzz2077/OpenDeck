<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileChange } from "$lib/profileLists";
	import type { ProfileGroup } from "$lib/profileNames";

	import LinkBreak from "phosphor-svelte/lib/LinkBreak";
	import Plus from "phosphor-svelte/lib/Plus";
	import DeleteButton from "./DeleteButton.svelte";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { createPageSorter } from "$lib/pageSorter";
	import { groupColour, type GroupColours } from "$lib/profileColours";
	import { profilePreviews } from "$lib/profilePreviews";
	import { profileManager } from "$lib/singletons";

	import { createEventDispatcher } from "svelte";
	import { flip } from "svelte/animate";

	export let device: DeviceInfo;
	export let group: ProfileGroup;
	export let groups: ProfileGroup[];
	export let colours: GroupColours;
	/** The profile that is open. */
	export let current: string;
	/** Clicking inside of this does not count as clicking outside. */
	export let opener: HTMLElement | undefined;
	export let change: (change: ProfileChange) => Promise<string | undefined>;
	export let addPage: () => Promise<void>;

	const dispatch = createEventDispatcher<{ close: void }>();

	let panel: HTMLElement;

	$: previews = $profilePreviews[device.id] ?? {};
	$: cell = Math.max(14, Math.min(24, 108 / device.columns));
	$: smallCell = Math.max(8, Math.min(16, 68 / device.columns));
	$: others = groups.filter((other) => other.pages[0].id != group.pages[0].id);

	const { order, dragged, sortable } = createPageSorter((pages) => change({ type: "sort_pages", pages }));
	$: if (!$dragged) $order = group.pages.map(({ id }) => id);
	$: titleOf = (id: string) => group.pages.find((page) => page.id == id)?.title ?? "";

	/** Pages whose button for deleting was clicked once. */
	let deleting: { [id: string]: boolean } = {};

	async function deletePage(id: string) {
		const index = group.pages.findIndex((page) => page.id == id);
		if (id == current) await $profileManager?.setProfile((group.pages[index + 1] ?? group.pages[index - 1]).id);
		await change({ type: "delete", pages: [id] });
	}

	async function setTitle(input: HTMLInputElement, id: string) {
		if (input.value.trim() != titleOf(id)) await change({ type: "name_page", id, title: input.value });
		// Numbers are not taken as titles.
		input.value = titleOf(id);
	}
</script>

<svelte:window
	on:pointerdown={({ target }) => {
		if (target instanceof Node && !panel.contains(target) && !opener?.contains(target)) dispatch("close");
	}}
	on:keydown={(event) => {
		if (event.key == "Escape") dispatch("close");
	}}
/>

<section
	bind:this={panel}
	class="absolute left-0 top-full z-20 flex flex-col gap-5 w-max min-w-[min(29rem,100%)] max-w-full mt-3 p-5 text-neutral-200 bg-neutral-900 rounded-3xl shadow-2xl"
	aria-label={$t("pages.label")}
>
	<div use:sortable class="relative flex flex-row flex-wrap gap-4">
		{#each $order as id, index (id)}
			<div
				animate:flip={{ duration: 160 }}
				class="group relative flex flex-col items-center gap-2 {$dragged == id ? 'z-10 opacity-60' : ''}"
				data-page={id}
				role="group"
				aria-label={$t("pages.n", { n: index + 1 })}
			>
				<button
					class="rounded-2xl touch-none outline-offset-3 outline-(--accent) {$dragged ? 'cursor-grabbing' : ''}"
					class:outline-solid={id == current}
					class:outline-4={id == current}
					data-drag
					on:click={() => $profileManager?.setProfile(id)}
					title={$order.length > 1 ? $t("pages.sort") : undefined}
					aria-label={$t("pages.n", { n: index + 1 }) + (titleOf(id) ? `, ${titleOf(id)}` : "")}
					aria-pressed={id == current}
				>
					<ProfilePreview {device} profile={previews[id]} {cell} />
				</button>
				{#if $order.length > 1}
					<input
						value={titleOf(id)}
						placeholder={$t("pages.n", { n: index + 1 })}
						on:change={(event) => setTitle(event.currentTarget, id)}
						on:keydown={(event) => {
							if (event.key == "Enter") event.currentTarget.blur();
						}}
						class="w-0 min-w-full h-7 px-1 text-center text-sm font-medium text-neutral-200 placeholder:text-neutral-400 hover:bg-neutral-700 focus:bg-neutral-700 transition-colors rounded-lg text-ellipsis"
						spellcheck="false"
						aria-label={$t("pages.title", { n: index + 1 })}
					/>
					<span
						class="absolute -top-2 -left-2 grid place-items-center w-6 h-6 text-xs font-bold rounded-full pointer-events-none {id == current
							? 'bg-(--accent) text-neutral-800'
							: 'bg-neutral-600'}"
						aria-hidden="true"
					>
						{index + 1}
					</span>
					<div
						class="absolute -top-2 -right-2 flex flex-row gap-1 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity"
						class:hidden={$dragged}
					>
						{#if !deleting[id]}
							<button
								class="grid place-items-center w-8 h-8 bg-neutral-200 text-neutral-800 rounded-full"
								on:click={() => change({ type: "disconnect", id })}
								title={$t("pages.disconnect")}
								aria-label="{$t('pages.disconnect')}: {$t('pages.n', { n: index + 1 })}"
							>
								<LinkBreak size="16" weight="bold" />
							</button>
						{/if}
						<DeleteButton
							label="{$t('profile_manager.delete')}: {$t('pages.n', { n: index + 1 })}"
							class="bg-neutral-200 text-neutral-800"
							bind:armed={deleting[id]}
							on:delete={() => deletePage(id)}
						/>
					</div>
				{/if}
			</div>
		{/each}

		<button class="flex flex-col items-center gap-2 text-neutral-300 hover:text-neutral-200" on:click={addPage}>
			<span
				class="grid place-items-center border-2 border-dashed border-neutral-500 rounded-2xl"
				style:width="{device.columns * cell + cell / 2}px"
				style:height="{device.rows * cell + cell / 2}px"
			>
				<Plus size="24" weight="bold" />
			</span>
			<span class="h-7 leading-7 text-sm font-medium">{$t("pages.new")}</span>
		</button>
	</div>

	{#if others.length}
		<div class="flex flex-col gap-2.5 w-0 min-w-full">
			<div>
				<h2 class="font-semibold">{$t("pages.connect")}</h2>
				<p class="text-sm text-neutral-400">{$t("pages.connect.hint")}</p>
			</div>
			<div class="flex flex-row flex-wrap gap-2 max-h-40 -mr-2 pr-2 overflow-y-auto">
				{#each others as other (other.pages[0].id)}
					<button
						class="flex flex-row items-center gap-2.5 p-1.5 pr-3.5 text-sm font-semibold rounded-2xl hover:brightness-125 transition-[filter]"
						style:background={groupColour(colours, other).stage}
						on:click={() => change({ type: "connect", id: group.pages[0].id, other: other.pages[0].id })}
					>
						<ProfilePreview {device} profile={previews[other.pages[0].id]} cell={smallCell} />
						{other.name}
					</button>
				{/each}
			</div>
		</div>
	{/if}
</section>
