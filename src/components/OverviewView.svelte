<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileSection } from "$lib/profileNames";

	import OverviewBranches from "./OverviewBranches.svelte";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { describeSlot } from "$lib/keyPanel";
	import { groupColour, type GroupColours } from "$lib/profileColours";
	import { arrangeGroups, findLinks, type ProfileLink } from "$lib/profileLinks";
	import { profileLists } from "$lib/profileLists";
	import { profileName } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { inspectedParentAction } from "$lib/propertyInspector";
	import { profileManager } from "$lib/singletons";
	import { view } from "$lib/view";

	export let device: DeviceInfo;
	export let sections: ProfileSection[];
	export let colours: GroupColours;
	export let selected: string;

	$: previews = $profilePreviews[device.id] ?? {};
	$: nameOf = (id: string) => profileName(id, $profileLists[device.id]);
	$: groups = sections.flatMap((section) => section.groups);
	$: root = groups.find(({ pages }) => pages.some(({ id }) => id == "Default")) ?? groups[0];

	$: links = findLinks(previews);
	$: ({ branches, unlinked } = root ? arrangeGroups(root, groups, links) : { branches: [], unlinked: [] });

	// The line from the first deck has to meet the ones between its branches, which end at the last of them and not at what is opened from there.
	let belowLast = 0;

	let focused: string | null = null;
	$: current = focused && previews[focused] ? focused : selected;
	$: incoming = links.filter(({ to }) => to == current);
	$: outgoing = links.filter(({ from }) => from == current);

	$: describeLink = ({ from, controller, position }: ProfileLink) => {
		return `${nameOf(from)}, ${describeSlot({ device: device.id, profile: from, controller, position }, device, $t)}`;
	};

	$: rootCell = Math.min(60, 320 / device.columns);
	$: cell = Math.max(14, Math.min(32, 176 / device.columns));

	async function open(id: string) {
		$inspectedParentAction = null;
		$view = "deck";
		await $profileManager?.openProfile(id);
	}
</script>

<section class="flex flex-col grow min-h-0" aria-label={$t("view.overview")}>
	<div class="flex flex-row flex-wrap shrink-0 items-baseline gap-x-5 px-8 pt-5 pb-0.5">
		<h1 class="font-bold text-4xl tracking-tight text-neutral-200">{$t("view.overview")}</h1>
		<p class="text-lg text-neutral-300">{$t("overview.hint")}</p>
	</div>

	<!-- The space at the top is for the outline of the first deck, which would be cut off otherwise. -->
	<div class="flex flex-col grow gap-5 min-h-0 px-8 pt-2.5 pb-4 overflow-auto">
		<div class="flex flex-row items-center my-auto">
			{#if root}
				{@const id = root.pages[0].id}
				<div class="flex flex-row shrink-0 items-center" style:margin-bottom="{belowLast}px">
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
					{#if branches.length}
						<!-- Starts at the outline while the deck is selected, instead of running through it. -->
						<span class="shrink-0 h-1 bg-neutral-500 {current == id ? 'w-6 ml-2' : 'w-8'}" aria-hidden="true"></span>
					{/if}
				</div>
			{/if}

			<div class="grow min-w-0">
				<OverviewBranches
					{device}
					{branches}
					{colours}
					{previews}
					{current}
					{cell}
					{describeLink}
					bind:belowLast
					on:focus={({ detail }) => (focused = detail)}
					on:open={({ detail }) => open(detail)}
				/>
			</div>
		</div>

		{#if unlinked.length}
			<div class="flex flex-col gap-3">
				<h2 class="text-neutral-300">{$t("overview.unlinked", { name: root?.name ?? "" })}</h2>
				<div class="flex flex-row flex-wrap gap-3">
					{#each unlinked as group (group.pages[0].id)}
						{@const colour = groupColour(colours, group)}
						<div class="flex flex-row flex-wrap items-center gap-4 p-3 rounded-3xl" style:background={colour.stage}>
							<span class="pl-2 font-bold text-lg text-neutral-200">{group.name}</span>
							{#each group.pages as { id, number } (id)}
								<button
									class="rounded-2xl outline-offset-3"
									class:outline-solid={current == id}
									class:outline-4={current == id}
									style:outline-color={colour.accent}
									on:click={() => (focused = id)}
									on:dblclick={() => open(id)}
									aria-label={group.pages.length > 1 ? `${group.name}, ${$t("pages.n", { n: number })}` : group.name}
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
		<h2 class="grow font-bold text-xl text-neutral-200">{nameOf(current)}</h2>
		{#if incoming.length}
			<div class="min-w-0 max-w-80">
				<p class="text-sm text-neutral-400">{$t("overview.opened_from")}</p>
				<p class="font-medium leading-tight text-neutral-200 line-clamp-2">
					{incoming.map(describeLink).join(" · ")}
				</p>
			</div>
		{/if}
		{#if outgoing.length}
			<div class="min-w-0 max-w-80">
				<p class="text-sm text-neutral-400">{$t("overview.leads_to")}</p>
				<p class="font-medium leading-tight text-neutral-200 line-clamp-2">{[...new Set(outgoing.map(({ to }) => nameOf(to)))].join(" · ")}</p>
			</div>
		{/if}
		<button class="shrink-0 h-12 px-6 font-bold text-neutral-800 bg-(--accent) rounded-2xl" on:click={() => open(current)}>{$t("overview.edit")}</button>
	</div>
</section>
