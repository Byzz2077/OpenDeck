<script lang="ts">
	import type { ActionState } from "$lib/ActionState";

	import FontField from "./FontField.svelte";
	import Switch from "./Switch.svelte";

	import { t } from "$lib/i18n";

	import { createEventDispatcher } from "svelte";

	export let state: ActionState;

	const dispatch = createEventDispatcher<{ change: Partial<ActionState> }>();
	const change = (changes: Partial<ActionState>) => dispatch("change", changes);

	const ALIGNMENTS = ["top", "middle", "bottom"] as const;
	const TEXT_COLOURS = ["#FFFFFF", "#FFD84A", "#FF9EC4", "#7CC8FF", "#7FE0B8", "#FF9A94", "#000000"];

	$: bold = state.style.includes("Bold");
	$: italic = state.style.includes("Italic");

	function setStyle(newBold: boolean, newItalic: boolean) {
		change({ style: newBold && newItalic ? "Bold Italic" : newBold ? "Bold" : newItalic ? "Italic" : "Regular" });
	}

	function setNumber(key: "size" | "stroke_size", input: HTMLInputElement) {
		const value = input.valueAsNumber;
		if (Number.isInteger(value) && value >= parseInt(input.min) && value <= parseInt(input.max)) change({ [key]: value });
	}
</script>

<div class="flex flex-col grow gap-4 pb-2 panel-scroll">
	<div class="grid grid-cols-3 gap-2" role="group" aria-label={$t("instance_editor.alignment")}>
		{#each ALIGNMENTS as alignment}
			{@const chosen = state.alignment == alignment}
			<button
				class="flex justify-center h-14 p-2.5 rounded-2xl {chosen ? 'bg-(--accent)' : 'bg-neutral-700 hover:bg-neutral-600'}"
				class:items-start={alignment == "top"}
				class:items-center={alignment == "middle"}
				class:items-end={alignment == "bottom"}
				on:click={() => change({ alignment })}
				title={$t(`instance_editor.alignment.${alignment}`)}
				aria-label={$t(`instance_editor.alignment.${alignment}`)}
				aria-pressed={chosen}
			>
				<span class="w-9 h-1.5 rounded-full {chosen ? 'bg-neutral-800' : 'bg-neutral-300'}"></span>
			</button>
		{/each}
	</div>

	<div class="flex flex-row flex-wrap items-center gap-2 py-1 pl-1" role="group" aria-label={$t("instance_editor.colour")}>
		{#each TEXT_COLOURS as colour}
			{@const chosen = state.colour.toUpperCase() == colour}
			<button
				class="w-8 h-8 border border-neutral-500 rounded-full"
				class:ring-2={chosen}
				class:ring-offset-2={chosen}
				class:ring-neutral-200={chosen}
				class:ring-offset-neutral-900={chosen}
				style:background={colour}
				on:click={() => change({ colour })}
				aria-label={colour}
				aria-pressed={chosen}
			></button>
		{/each}
		<input
			type="color"
			value={state.colour.slice(0, 7)}
			on:input={(event) => change({ colour: event.currentTarget.value })}
			class="colour-input"
			aria-label={$t("instance_editor.colour")}
		/>
	</div>

	<div class="flex flex-row items-center gap-3">
		<label for="editor-size" class="shrink-0 text-neutral-400">{$t("instance_editor.font.size")}</label>
		<input
			type="range"
			min="6"
			max="48"
			value={state.size}
			on:input={(event) => setNumber("size", event.currentTarget)}
			class="grow min-w-0"
			aria-label={$t("instance_editor.font.size")}
		/>
		<input
			type="number"
			min="1"
			max="200"
			value={state.size}
			on:input={(event) => setNumber("size", event.currentTarget)}
			class="w-16 h-10 px-2 text-center bg-neutral-700 rounded-xl"
			id="editor-size"
		/>
	</div>

	<div class="flex flex-row gap-2">
		<FontField value={state.family} on:change={({ detail }) => change({ family: detail })} />
		<div class="flex flex-row shrink-0 gap-1">
			<button class="style-button font-bold" class:chosen={bold} on:click={() => setStyle(!bold, italic)} aria-pressed={bold}>B</button>
			<button class="style-button italic" class:chosen={italic} on:click={() => setStyle(bold, !italic)} aria-pressed={italic}>I</button>
			<button
				class="style-button underline"
				class:chosen={state.underline}
				on:click={() => change({ underline: !state.underline })}
				aria-pressed={state.underline}>U</button
			>
		</div>
	</div>

	<div class="flex flex-row items-center gap-3">
		<label for="editor-outline" class="grow text-neutral-400">{$t("instance_editor.outline")}</label>
		<input
			type="color"
			value={state.stroke_colour.slice(0, 7)}
			on:input={(event) => change({ stroke_colour: event.currentTarget.value })}
			class="colour-input"
			aria-label={$t("instance_editor.stroke")}
		/>
		<input
			type="number"
			min="0"
			max="100"
			value={state.stroke_size}
			on:input={(event) => setNumber("stroke_size", event.currentTarget)}
			class="w-16 h-10 px-2 text-center bg-neutral-700 rounded-xl"
			id="editor-outline"
		/>
	</div>

	<Switch label={$t("instance_editor.show")} checked={state.show} on:change={({ detail }) => change({ show: detail })} />
</div>

<style>
	.style-button {
		width: 2.75rem;
		height: 2.75rem;
		border-radius: 0.875rem;
		background: var(--color-neutral-700);
	}

	.style-button.chosen {
		background: var(--accent);
		color: var(--color-neutral-800);
	}
</style>
