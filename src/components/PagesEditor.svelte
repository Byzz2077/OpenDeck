<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileGroup } from "$lib/profileNames";

	import LinkBreak from "phosphor-svelte/lib/LinkBreak";
	import Pencil from "phosphor-svelte/lib/PencilSimple";
	import Plus from "phosphor-svelte/lib/Plus";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { savePages } from "$lib/pageSets";
	import { chooseColour, groupColour, type GroupColours } from "$lib/profileColours";
	import { displayName, newPageId } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { profileManager } from "$lib/singletons";

	import { message } from "@tauri-apps/plugin-dialog";
	import { createEventDispatcher, tick } from "svelte";
	import { flip } from "svelte/animate";

	export let device: DeviceInfo;
	export let group: ProfileGroup;
	export let groups: ProfileGroup[];
	export let colours: GroupColours;
	/** The profile that is open. */
	export let current: string;
	/** Clicking this does not count as clicking outside. */
	export let opener: HTMLElement | undefined;

	const dispatch = createEventDispatcher<{ close: void }>();

	let panel: HTMLElement;

	$: previews = $profilePreviews[device.id] ?? {};
	$: cell = Math.max(14, Math.min(24, 108 / device.columns));
	$: smallCell = Math.max(8, Math.min(16, 68 / device.columns));
	$: others = groups.filter((other) => other != group);

	let order: string[] = [];
	$: if (!dragged) order = group.pages.map(({ id }) => id);

	let queue: Promise<void> = Promise.resolve();
	/** Changes wait for each other, so that each of them starts with what the one before has saved. */
	function run(change: () => Promise<void>): Promise<void> {
		queue = queue.then(async () => {
			try {
				await change();
				await tick();
			} catch (error: any) {
				message(String(error?.message ?? error), { title: $t("pages.failed"), buttons: { ok: $t("dialog.ok") } });
			}
		});
		return queue;
	}

	const save = (change: (pages: string[]) => string[], name?: string) =>
		run(async () => {
			const before = group.pages.map(({ id }) => id);
			const pages = change(before);
			// The colour belongs to the first page.
			if (pages[0] != before[0] && colours[before[0]]) chooseColour(device.id, pages[0], colours[before[0]]);
			await savePages(device.id, group, name ?? group.name, pages);
		});

	/** Saves the order that is shown. */
	function saveOrder() {
		const shown = order;
		return save((pages) => [...shown.filter((id) => pages.includes(id)), ...pages.filter((id) => !shown.includes(id))]);
	}

	const add = () =>
		run(async () => {
			const before = group;
			const id = newPageId(
				group,
				groups.flatMap(({ pages }) => pages.map(({ id }) => id)),
			);
			// Opening a profile that does not exist creates it.
			await $profileManager?.setProfile(id);
			await savePages(device.id, before, before.name, [...before.pages.map(({ id }) => id), id]);
			dispatch("close");
		});

	function connect(other: ProfileGroup) {
		const added = other.pages.map(({ id }) => id);
		return save((pages) => [...pages.filter((id) => !added.includes(id)), ...added]);
	}

	function rename(input: HTMLInputElement) {
		const name = input.value.trim();
		if (name && name != group.name) save((pages) => pages, name);
		else input.value = group.name;
	}

	let list: HTMLElement;
	let cards: { [id: string]: HTMLElement } = {};
	let dragged: string | null = null;
	let start: { id: string; x: number; y: number } | null = null;

	function move(id: string, index: number) {
		const rest = order.filter((other) => other != id);
		order = [...rest.slice(0, index), id, ...rest.slice(index)];
	}

	function drag(event: PointerEvent) {
		if (!start || (!dragged && Math.hypot(event.clientX - start.x, event.clientY - start.y) < 6)) return;
		dragged = start.id;
		const { left, top } = list.getBoundingClientRect();
		// These do not change while a page slides to its place.
		const distance = (id: string) => {
			const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = cards[id];
			return Math.hypot(event.clientX - left - offsetLeft - offsetWidth / 2, event.clientY - top - offsetTop - offsetHeight / 2);
		};
		const nearest = order.reduce((best, id) => (distance(id) < distance(best) ? id : best));
		if (nearest != dragged) move(dragged, order.indexOf(nearest));
	}

	/** Letting go of a page that was dragged also counts as a click. */
	let ignoreClick = false;

	async function drop() {
		start = null;
		if (!dragged) return;
		ignoreClick = true;
		setTimeout(() => (ignoreClick = false));
		await saveOrder();
		dragged = null;
	}

	function open(id: string) {
		if (!ignoreClick) $profileManager?.setProfile(id);
	}

	function handleKeydown(event: KeyboardEvent, id: string) {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		const index = order.indexOf(id) + (step ?? 0);
		if (!step || !order[index]) return;
		event.preventDefault();
		move(id, index);
		saveOrder();
	}
</script>

<svelte:window
	on:pointerdown={({ target }) => {
		if (target instanceof Node && !panel.contains(target) && !opener?.contains(target)) dispatch("close");
	}}
	on:keydown={(event) => {
		if (event.key == "Escape") dispatch("close");
	}}
	on:pointermove={drag}
	on:pointerup={drop}
	on:pointercancel={() => {
		start = dragged = null;
	}}
/>

<section
	bind:this={panel}
	class="absolute left-0 top-full z-20 flex flex-col gap-5 w-max min-w-[min(29rem,100%)] max-w-full mt-3 p-5 text-neutral-200 bg-neutral-900 rounded-3xl shadow-2xl"
	aria-label={$t("pages.label")}
>
	{#if group.pages.length > 1}
		<label class="flex flex-row items-center gap-2 self-start max-w-full text-neutral-400 focus-within:text-neutral-200">
			<input
				value={group.name}
				on:change={(event) => rename(event.currentTarget)}
				on:keydown={(event) => {
					if (event.key == "Enter") event.currentTarget.blur();
				}}
				class="min-w-0 field-sizing-content font-bold text-xl text-neutral-200"
				spellcheck="false"
				aria-label={$t("pages.name")}
			/>
			<Pencil size="16" />
		</label>
	{/if}

	<div bind:this={list} class="relative flex flex-row flex-wrap gap-4">
		{#each order as id, index (id)}
			<div
				animate:flip={{ duration: 160 }}
				bind:this={cards[id]}
				class="group relative flex flex-col items-center gap-2 {dragged == id ? 'z-10 opacity-60' : ''}"
			>
				<button
					class="rounded-2xl touch-none outline-offset-3 outline-(--accent) {dragged ? 'cursor-grabbing' : ''}"
					class:outline-solid={id == current}
					class:outline-4={id == current}
					on:pointerdown={(event) => {
						if (!event.button) start = { id, x: event.clientX, y: event.clientY };
					}}
					on:click={() => open(id)}
					on:keydown={(event) => handleKeydown(event, id)}
					title={displayName(id)}
					aria-label="{$t('pages.n', { n: index + 1 })}, {displayName(id)}"
					aria-pressed={id == current}
				>
					<ProfilePreview {device} profile={previews[id]} {cell} />
				</button>
				<span class="w-0 min-w-full text-center text-sm font-medium truncate">{displayName(id)}</span>
				{#if order.length > 1}
					<span
						class="absolute -top-2 -left-2 grid place-items-center w-6 h-6 text-xs font-bold rounded-full pointer-events-none {id == current
							? 'bg-(--accent) text-neutral-800'
							: 'bg-neutral-600'}"
						aria-hidden="true"
					>
						{index + 1}
					</span>
				{/if}
				{#if order.length > 1}
					<button
						class="absolute -top-2 -right-2 grid place-items-center w-8 h-8 bg-neutral-200 text-neutral-800 rounded-full opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity"
						on:click={() => save((pages) => pages.filter((other) => other != id))}
						title={$t("pages.disconnect", { name: displayName(id) })}
						aria-label={$t("pages.disconnect", { name: displayName(id) })}
					>
						<LinkBreak size="16" weight="bold" />
					</button>
				{/if}
			</div>
		{/each}

		<button class="flex flex-col items-center gap-2 text-neutral-300 hover:text-neutral-200" on:click={add}>
			<span
				class="grid place-items-center border-2 border-dashed border-neutral-500 rounded-2xl"
				style:width="{device.columns * cell + cell / 2}px"
				style:height="{device.rows * cell + cell / 2}px"
			>
				<Plus size="24" weight="bold" />
			</span>
			<span class="text-sm font-medium">{$t("pages.new")}</span>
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
						on:click={() => connect(other)}
					>
						<ProfilePreview {device} profile={previews[other.pages[0].id]} cell={smallCell} />
						{other.name}
					</button>
				{/each}
			</div>
		</div>
	{/if}
</section>
