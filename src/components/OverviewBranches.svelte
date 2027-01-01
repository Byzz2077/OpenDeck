<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { groupColour, type GroupColours } from "$lib/profileColours";
	import type { ProfileBranch, ProfileLink } from "$lib/profileLinks";
	import { getImage } from "$lib/rendererHelper";

	import { createEventDispatcher } from "svelte";

	export let device: DeviceInfo;
	export let branches: ProfileBranch[];
	export let colours: GroupColours;
	export let previews: { [profile: string]: Profile };
	export let current: string;
	/** Size of a key in the previews, in pixels. */
	export let cell: number;
	export let describeLink: (link: ProfileLink) => string;
	/** Whether these are opened from another branch, instead of from the first deck. */
	export let nested: boolean = false;
	/** Height of what is opened from the last branch, in pixels. */
	export let belowLast: number = 0;

	const dispatch = createEventDispatcher<{ focus: string; open: string }>();

	let heights: number[] = [];
	$: belowLast = branches[branches.length - 1]?.branches.length ? (heights[branches.length - 1] ?? 0) : 0;

	function linkImage({ from, controller, position }: ProfileLink): string {
		const instance = (controller == "Encoder" ? previews[from]?.sliders : previews[from]?.keys)?.[position];
		const state = instance?.states[instance.current_state];
		return getImage(state?.image_override ?? state?.image, instance?.action.icon);
	}
</script>

<ul class="flex flex-col gap-2.5">
	{#each branches as { group, link, branches: inner }, i (group.pages[0].id)}
		{@const colour = groupColour(colours, group)}
		{@const above = nested || i > 0}
		{@const below = i < branches.length - 1}
		<li>
			<div class="flex flex-row items-stretch">
				<div class="relative shrink-0 {nested ? 'w-9' : 'w-12'}" aria-hidden="true">
					{#if below && !above}
						<span class="absolute left-0 top-[calc(50%-2px)] bottom-0 w-4 border-t-4 border-l-4 border-neutral-500 rounded-tl-2xl"></span>
					{:else if above && !below}
						<span class="absolute left-0 -top-2.5 bottom-[calc(50%-2px)] w-4 border-b-4 border-l-4 border-neutral-500 rounded-bl-2xl"></span>
					{:else}
						<span class="absolute left-0 top-[calc(50%-2px)] w-4 h-1 bg-neutral-500"></span>
						{#if above}
							<span class="absolute left-0 -top-2.5 bottom-0 w-1 bg-neutral-500"></span>
						{/if}
					{/if}
					<span class="absolute left-4 right-0 top-[calc(50%-2px)] h-1" style:background="linear-gradient(to right, var(--color-neutral-500), {colour.accent})"
					></span>
				</div>
				<div class="flex flex-row grow items-center min-w-0 {nested ? 'gap-x-4 p-2 rounded-2xl' : 'gap-x-5 p-2.5 rounded-3xl'}" style:background={colour.stage}>
					<img
						src={linkImage(link)}
						alt={describeLink(link)}
						title={describeLink(link)}
						class="shrink-0 ml-1 object-cover bg-key {nested ? 'w-10 h-10 rounded-xl' : 'w-14 h-14 rounded-2xl'}"
						style:box-shadow="0 0 0 3px {colour.accent}"
					/>
					<span class="shrink-0 w-36 font-bold leading-tight text-neutral-200" class:text-lg={!nested}>{group.name}</span>
					<div class="flex flex-row flex-wrap min-w-0 {nested ? 'gap-x-4 gap-y-2' : 'gap-x-5 gap-y-3'}">
						{#each group.pages as { id, number } (id)}
							<button
								class="rounded-2xl outline-offset-3"
								class:outline-solid={current == id}
								class:outline-4={current == id}
								style:outline-color={colour.accent}
								on:click={() => dispatch("focus", id)}
								on:dblclick={() => dispatch("open", id)}
								aria-label={group.pages.length > 1 ? `${group.name}, ${$t("pages.n", { n: number })}` : group.name}
							>
								<ProfilePreview {device} profile={previews[id]} cell={nested ? cell * 0.75 : cell} />
							</button>
						{/each}
					</div>
				</div>
			</div>

			{#if inner.length}
				<div class="relative pt-2.5 {nested ? 'pl-16' : 'pl-22'}" bind:offsetHeight={heights[i]}>
					{#if below}
						<span class="absolute left-0 inset-y-0 w-1 bg-neutral-500" aria-hidden="true"></span>
					{/if}
					<svelte:self {device} branches={inner} {colours} {previews} {current} {cell} {describeLink} nested on:focus on:open />
				</div>
			{/if}
		</li>
	{/each}
</ul>
