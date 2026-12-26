<script lang="ts">
	import { t } from "$lib/i18n";

	import { invoke } from "@tauri-apps/api/core";
	import { createEventDispatcher, onMount } from "svelte";

	export let value: string;

	const dispatch = createEventDispatcher<{ change: string }>();

	const BUNDLED = ["Liberation Sans", "Archivo Black", "Comic Neue", "Courier Prime", "Tinos", "Anton", "Liberation Serif", "Open Sans", "Fira Sans"];
	let fonts: string[] = BUNDLED;
	onMount(async () => {
		const installed = await invoke<string[]>("get_fonts");
		fonts = [...BUNDLED, ...installed.filter((font) => !BUNDLED.includes(font))];
	});

	let open = false;
	/** What has been typed since the list was opened. Until then, every font is shown. */
	let query = "";
	let active = -1;
	let list: HTMLDivElement;
	$: matching = fonts.filter((font) => font.toLowerCase().includes(query.toLowerCase()));

	function show() {
		open = true;
		query = "";
		active = -1;
	}

	function choose(font: string) {
		open = false;
		dispatch("change", font);
	}

	function handleKeydown(event: KeyboardEvent) {
		if (event.key == "ArrowDown" || event.key == "ArrowUp") {
			if (!open) show();
			active = Math.min(Math.max(active + (event.key == "ArrowDown" ? 1 : -1), 0), matching.length - 1);
			list?.children[active]?.scrollIntoView({ block: "nearest" });
		} else if (event.key == "Enter" && open && matching[active]) {
			choose(matching[active]);
		} else if (event.key == "Escape" && open) {
			open = false;
		} else {
			return;
		}
		event.preventDefault();
		event.stopPropagation();
	}
</script>

<div class="relative grow min-w-0">
	<input
		{value}
		on:focus={show}
		on:click={() => !open && show()}
		on:blur={() => (open = false)}
		on:input={(event) => {
			open = true;
			active = -1;
			query = event.currentTarget.value;
			dispatch("change", query);
		}}
		on:keydown={handleKeydown}
		placeholder={$t("instance_editor.font.placeholder")}
		class="w-full h-11 px-4 bg-neutral-700 rounded-2xl"
		spellcheck="false"
		role="combobox"
		aria-expanded={open}
		aria-controls="editor-fonts"
		aria-label={$t("instance_editor.font")}
	/>
	{#if open && matching.length > 0}
		<div
			bind:this={list}
			class="absolute z-10 top-full left-0 w-full max-h-40 mt-1.5 p-1.5 overflow-y-auto bg-neutral-600 rounded-2xl shadow-2xl"
			id="editor-fonts"
			role="listbox"
		>
			{#each matching as font, i}
				<!-- Not a click, as the field would lose focus first. -->
				<!-- svelte-ignore a11y-interactive-supports-focus -->
				<div
					class="px-3 py-2 truncate rounded-xl cursor-pointer hover:bg-neutral-500 {i == active || font == value ? 'bg-neutral-500' : ''}"
					style:font-family={`"${font}"`}
					role="option"
					aria-selected={font == value}
					on:mousedown|preventDefault={() => choose(font)}
				>
					{font}
				</div>
			{/each}
		</div>
	{/if}
</div>
