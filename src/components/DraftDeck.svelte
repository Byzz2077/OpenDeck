<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Check from "phosphor-svelte/lib/Check";
	import KeyImage from "./KeyImage.svelte";

	import { type DraftChange, instanceIn, parseSlot } from "$lib/assistant";
	import { t } from "$lib/i18n";
	import { describeInstance, describeSlot } from "$lib/keyPanel";
	import { profileLists } from "$lib/profileLists";

	/** Shows a profile on the deck, with the keys that a draft changes standing out. */
	export let device: DeviceInfo;
	export let profile: Profile | undefined;
	export let name: string;
	export let changes: DraftChange[];
	export let chosen: Set<DraftChange>;
	export let selected: DraftChange | undefined;

	$: keys = device.rows * device.columns;
	$: touchPoints = Array.from({ length: device.touchpoints }, (_, i) => `Keypad.${keys + i}`);
	$: bottom = [...touchPoints.slice(0, 1), ...Array.from({ length: device.infobars }, (_, i) => `Infobar.${i}`), ...touchPoints.slice(1)];
	$: rows = [Array.from({ length: keys }, (_, i) => `Keypad.${i}`), Array.from({ length: device.encoders }, (_, i) => `Encoder.${i}`)];

	$: find = (slot: string) => changes.find((change) => change.slot == slot);
	$: label = (slot: string) => {
		const instance = instanceIn(profile, slot);
		const place = describeSlot({ device: device.id, profile: "", ...parseSlot(slot) }, device, $t);
		return `${place}: ${instance ? describeInstance(instance, name, $profileLists[device.id] ?? [], $t) : $t("assistant.empty")}`;
	};
</script>

<div class="flex flex-col gap-3 p-5 rounded-[2rem] bg-deck shadow-deck" style:width="{device.columns * 96}px">
	{#each rows as slots}
		{#if slots.length > 0}
			<div class="grid gap-3" style:grid-template-columns="repeat({slots.length == keys ? device.columns : slots.length}, minmax(0, 1fr))">
				{#each slots as slot (slot)}
					{@const change = find(slot)}
					<button
						class="slot aspect-square {slot.startsWith('Encoder') ? 'rounded-full' : 'rounded-2xl'}"
						class:unchanged={!change}
						class:selected={change && change == selected}
						on:click={() => (selected = change)}
						disabled={!change}
						title={label(slot)}
						aria-label={label(slot)}
						aria-pressed={change ? change == selected : undefined}
					>
						<span class="block w-full h-full overflow-hidden bg-key" style:border-radius="inherit"><KeyImage instance={instanceIn(profile, slot)} /></span>
						{#if change && chosen.has(change)}
							<span class="tick"><Check size="13" weight="bold" /></span>
						{/if}
					</button>
				{/each}
			</div>
		{/if}
	{/each}
	{#if bottom.length > 0}
		<div class="flex flex-row gap-3 h-12">
			{#each bottom as slot (slot)}
				{@const change = find(slot)}
				{@const instance = instanceIn(profile, slot)}
				<button
					class="slot min-w-0 rounded-xl {slot.startsWith('Infobar') ? 'flex-2' : 'flex-1'}"
					class:unchanged={!change}
					class:selected={change && change == selected}
					on:click={() => (selected = change)}
					disabled={!change}
					title={label(slot)}
					aria-label={label(slot)}
					aria-pressed={change ? change == selected : undefined}
				>
					{#if slot.startsWith("Infobar")}
						<span class="block w-full h-full overflow-hidden bg-key rounded-xl"><KeyImage {instance} wide /></span>
					{:else}
						<span class="flex justify-center items-center w-full h-full px-1.5 text-xs leading-tight font-semibold bg-deck-touch rounded-xl">
							<span class="line-clamp-2">{instance ? describeInstance(instance, name, $profileLists[device.id] ?? [], $t) : ""}</span>
						</span>
					{/if}
					{#if change && chosen.has(change)}
						<span class="tick"><Check size="13" weight="bold" /></span>
					{/if}
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.slot {
		position: relative;
		outline-offset: 3px;
	}

	.slot:not(.unchanged) {
		outline: 3px solid color-mix(in srgb, var(--accent) 55%, transparent);
	}

	.slot.selected {
		outline-color: var(--accent);
		outline-width: 4px;
	}

	.unchanged {
		opacity: 0.38;
		cursor: default;
	}

	.tick {
		position: absolute;
		top: -0.5rem;
		right: -0.5rem;
		display: grid;
		place-items: center;
		width: 1.5rem;
		height: 1.5rem;
		border-radius: 50%;
		background: var(--accent);
		color: var(--color-neutral-800);
	}
</style>
