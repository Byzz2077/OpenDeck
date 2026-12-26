<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileGroup, ProfileSection } from "$lib/profileNames";

	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { describeSlot } from "$lib/keyPanel";
	import { groupColour, type GroupColours } from "$lib/profileColours";
	import { linkedProfile } from "$lib/profileIcons";
	import { displayName } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { inspectedParentAction } from "$lib/propertyInspector";
	import { getImage } from "$lib/rendererHelper";
	import { profileManager } from "$lib/singletons";
	import { view } from "$lib/view";

	export let device: DeviceInfo;
	export let sections: ProfileSection[];
	export let colours: GroupColours;
	export let selected: string;

	type Link = { from: string; to: string; key: number; image: string };

	$: previews = $profilePreviews[device.id] ?? {};
	$: groups = sections.flatMap((section) => section.groups);
	$: root = groups.find(({ pages }) => pages[0].id == "Default") ?? groups[0];

	$: links = Object.values(previews).flatMap((profile) =>
		profile.keys.flatMap((instance, key): Link[] => {
			const target = linkedProfile(instance?.settings);
			if (!instance || !target || !previews[target]) return [];
			const state = instance.states[instance.current_state];
			const image = getImage(state?.image_override ?? state?.image, instance.action.icon);
			const hold = instance.settings?.hold;
			const targets = typeof hold == "string" && hold != target && previews[hold] ? [target, hold] : [target];
			return targets.map((to) => ({ from: profile.id, to, key, image }));
		}),
	);

	type Row = { group: ProfileGroup; link: Link | undefined };
	$: rows = groups
		.filter((group) => group != root)
		.map((group): Row => ({ group, link: links.find(({ from, to }) => from == root?.pages[0].id && group.pages.some(({ id }) => id == to)) }));
	$: linked = rows.filter(({ link }) => link);
	$: unlinked = rows.filter(({ link }) => !link);

	let focused: string | null = null;
	$: current = focused && previews[focused] ? focused : selected;
	$: incoming = links.filter(({ to }) => to == current);
	$: outgoing = links.filter(({ from }) => from == current);

	$: describeKey = (key: number) => describeSlot({ device: device.id, profile: "", controller: "Keypad", position: key }, device, $t);

	$: rootCell = Math.min(60, 320 / device.columns);
	$: cell = Math.max(14, Math.min(32, 176 / device.columns));

	async function open(id: string) {
		$inspectedParentAction = null;
		$view = "deck";
		await $profileManager?.openProfile(id);
	}
</script>

<section class="flex flex-col grow min-h-0" aria-label={$t("view.overview")}>
	<div class="flex flex-row flex-wrap shrink-0 items-baseline gap-x-5 px-8 pt-5 pb-3">
		<h1 class="font-bold text-4xl tracking-tight text-neutral-200">{$t("view.overview")}</h1>
		<p class="text-lg text-neutral-300">{$t("overview.hint")}</p>
	</div>

	<div class="flex flex-col grow gap-5 min-h-0 px-8 pb-4 overflow-auto">
		<div class="flex flex-row items-center my-auto">
			{#if root}
				{@const id = root.pages[0].id}
				<button
					class="shrink-0 p-4 text-left bg-deck rounded-4xl shadow-deck outline-offset-4 outline-(--accent)"
					class:outline-solid={current == id}
					class:outline-4={current == id}
					on:click={() => (focused = id)}
					on:dblclick={() => open(id)}
				>
					<span class="block px-2 pb-1 font-bold text-xl text-neutral-200">{root.name}</span>
					<ProfilePreview {device} profile={previews[id]} cell={rootCell} plain />
				</button>
				{#if linked.length}
					<!-- Starts at the outline while the deck is selected, instead of running through it. -->
					<span class="shrink-0 h-1 bg-neutral-500 {current == id ? 'w-6 ml-2' : 'w-8'}" aria-hidden="true"></span>
				{/if}
			{/if}

			<div class="flex flex-col grow gap-2.5 min-w-0">
				{#each linked as { group, link }, i (group.pages[0].id)}
					{@const colour = groupColour(colours, group)}
					<div class="flex flex-row items-stretch">
						<div class="relative shrink-0 w-12" aria-hidden="true">
							{#if linked.length > 1 && i == 0}
								<span class="absolute left-0 top-[calc(50%-2px)] bottom-0 w-4 border-t-4 border-l-4 border-neutral-500 rounded-tl-2xl"></span>
							{:else if linked.length > 1 && i == linked.length - 1}
								<span class="absolute left-0 -top-2.5 bottom-[calc(50%-2px)] w-4 border-b-4 border-l-4 border-neutral-500 rounded-bl-2xl"></span>
							{:else}
								<span class="absolute left-0 top-[calc(50%-2px)] w-4 h-1 bg-neutral-500"></span>
								{#if linked.length > 1}
									<span class="absolute left-0 -top-2.5 bottom-0 w-1 bg-neutral-500"></span>
								{/if}
							{/if}
							<span
								class="absolute left-4 right-0 top-[calc(50%-2px)] h-1"
								style:background="linear-gradient(to right, var(--color-neutral-500), {colour.accent})"
							></span>
						</div>
						<div class="flex flex-row flex-wrap grow items-center gap-x-5 gap-y-3 min-w-0 p-2.5 rounded-3xl" style:background={colour.stage}>
							<img
								src={link?.image}
								alt={link ? describeKey(link.key) : ""}
								title={link ? `${root.name}, ${describeKey(link.key)}` : ""}
								class="shrink-0 w-14 h-14 ml-1 object-cover bg-key rounded-2xl"
								style:box-shadow="0 0 0 3px {colour.accent}"
							/>
							<span class="shrink-0 w-36 font-bold text-lg leading-tight text-neutral-200">{group.name}</span>
							{#each group.pages as { id, label } (id)}
								<button
									class="rounded-2xl outline-offset-3"
									class:outline-solid={current == id}
									class:outline-4={current == id}
									style:outline-color={colour.accent}
									on:click={() => (focused = id)}
									on:dblclick={() => open(id)}
									aria-label={group.pages.length > 1 ? `${group.name}, ${label}` : group.name}
								>
									<ProfilePreview {device} profile={previews[id]} {cell} />
								</button>
							{/each}
						</div>
					</div>
				{/each}
			</div>
		</div>

		{#if unlinked.length}
			<div class="flex flex-col gap-3">
				<h2 class="text-neutral-300">{$t("overview.unlinked", { name: root?.name ?? "" })}</h2>
				<div class="flex flex-row flex-wrap gap-3">
					{#each unlinked as { group } (group.pages[0].id)}
						{@const colour = groupColour(colours, group)}
						<div class="flex flex-row flex-wrap items-center gap-4 p-3 rounded-3xl" style:background={colour.stage}>
							<span class="pl-2 font-bold text-lg text-neutral-200">{group.name}</span>
							{#each group.pages as { id, label } (id)}
								<button
									class="rounded-2xl outline-offset-3"
									class:outline-solid={current == id}
									class:outline-4={current == id}
									style:outline-color={colour.accent}
									on:click={() => (focused = id)}
									on:dblclick={() => open(id)}
									aria-label={group.pages.length > 1 ? `${group.name}, ${label}` : group.name}
								>
									<ProfilePreview {device} profile={previews[id]} {cell} />
								</button>
							{/each}
						</div>
					{/each}
				</div>
			</div>
		{/if}
	</div>

	<div class="flex flex-row flex-wrap shrink-0 items-center gap-x-8 gap-y-3 mx-5 mb-5 p-3.5 pl-6 bg-neutral-900 rounded-3xl">
		<h2 class="grow font-bold text-xl text-neutral-200">{displayName(current)}</h2>
		{#if incoming.length}
			<div class="min-w-0 max-w-80">
				<p class="text-sm text-neutral-400">{$t("overview.opened_from")}</p>
				<p class="font-medium leading-tight text-neutral-200 line-clamp-2">
					{incoming.map(({ from, key }) => `${displayName(from)}, ${describeKey(key)}`).join(" · ")}
				</p>
			</div>
		{/if}
		{#if outgoing.length}
			<div class="min-w-0 max-w-80">
				<p class="text-sm text-neutral-400">{$t("overview.leads_to")}</p>
				<p class="font-medium leading-tight text-neutral-200 line-clamp-2">{[...new Set(outgoing.map(({ to }) => displayName(to)))].join(" · ")}</p>
			</div>
		{/if}
		<button class="shrink-0 h-12 px-6 font-bold text-neutral-800 bg-(--accent) rounded-2xl" on:click={() => open(current)}>{$t("overview.edit")}</button>
	</div>
</section>
