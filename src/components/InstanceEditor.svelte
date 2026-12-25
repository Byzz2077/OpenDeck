<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";

	import { t } from "$lib/i18n";
	import { renderImage, resizeImage } from "$lib/rendererHelper";

	import { invoke } from "@tauri-apps/api/core";
	import { getCurrentWebview } from "@tauri-apps/api/webview";
	import { onMount } from "svelte";

	export let instance: ActionInstance;

	let state: number = 0;
	let bold: boolean;
	let italic: boolean;

	const ALIGNMENTS = ["top", "middle", "bottom"] as const;
	const TEXT_COLOURS = ["#FFFFFF", "#FFD84A", "#FF9EC4", "#7CC8FF", "#7FE0B8", "#FF9A94", "#000000"];

	function setStyle(newBold: boolean, newItalic: boolean) {
		instance.states[state].style = newBold && newItalic ? "Bold Italic" : newBold ? "Bold" : newItalic ? "Italic" : "Regular";
	}

	let fonts: string[] = [];
	onMount(async () => {
		fonts = await invoke("get_fonts");
	});

	let fileInput: HTMLInputElement;
	let solidColourInput: HTMLInputElement;

	function adjustImageScale(delta: number) {
		const next = (instance.states[state].image_scale || 100) + delta;
		instance.states[state].image_scale = Math.max(10, Math.min(200, next));
	}

	function handleDrop(event: DragEvent) {
		event.preventDefault();

		const file = event.dataTransfer?.files?.[0];
		if (!file || !file.type.startsWith("image/")) return;
		const reader = new FileReader();

		reader.onload = async () => {
			let result = reader.result?.toString();
			if (result) {
				let resized = await resizeImage(result);
				if (resized) instance.states[state].image_override = resized;
				else instance.states[state].image_override = result;
			}
		};

		reader.readAsDataURL(file);
	}

	let dragActive = false;

	// WebKitGTK doesn't expose dropped files to the frontend, so Tauri's native drag and drop is enabled on Linux only,
	// as it prevents HTML5 drag and drop from working on other platforms. The position is already in CSS pixels on Linux.
	function isOverIcon(position: { x: number; y: number }) {
		return !!document.elementFromPoint(position.x, position.y)?.closest("[data-drop-icon]");
	}

	async function setImageFromPath(path: string) {
		try {
			const dataUrl = await invoke<string>("read_image_file", { path });
			const resized = await resizeImage(dataUrl);
			if (instance.states[state]) instance.states[state].image_override = resized ?? dataUrl;
		} catch (error) {
			console.error("Could not read the dropped image", error);
		}
	}

	onMount(() => {
		let unlisten: (() => void) | undefined;
		getCurrentWebview()
			.onDragDropEvent((event) => {
				const payload = event.payload;
				if (payload.type === "leave") {
					dragActive = false;
				} else if (payload.type === "over") {
					dragActive = isOverIcon(payload.position);
				} else if (payload.type === "drop") {
					const overIcon = isOverIcon(payload.position);
					dragActive = false;
					if (overIcon && payload.paths?.length) setImageFromPath(payload.paths[0]);
				}
			})
			.then((un) => (unlisten = un));
		return () => unlisten?.();
	});

	function update(instance: ActionInstance) {
		bold = instance.states[state].style.includes("Bold");
		italic = instance.states[state].style.includes("Italic");
	}
	$: update(instance);
	$: invoke("set_state", { context: instance.context, index: state, state: instance.states[state] });

	let canvas: HTMLCanvasElement;
	$: renderImage(canvas, null, instance.states[state], instance.action.states[state]?.image ?? instance.action.icon, false, false, true, false, false, 0);
</script>

<div class="flex flex-col gap-5 pb-2 text-neutral-200">
	{#if instance.states.length > 1}
		<div class="flex flex-row gap-1 p-1 bg-neutral-700 rounded-2xl" role="group" aria-label={$t("instance_editor.state")}>
			{#each instance.states as _, i}
				<button
					class="grow h-10 px-2 font-medium rounded-xl {state == i ? 'bg-neutral-200 text-neutral-800' : ''}"
					on:click={() => (state = i)}
					aria-pressed={state == i}
				>
					{instance.states.length > 3 ? i + 1 : $t("instance_editor.state.n", { n: i + 1 })}
				</button>
			{/each}
		</div>
	{/if}

	<div class="flex flex-row items-center gap-4">
		<button
			data-drop-icon
			class="shrink-0 w-28 h-28 overflow-hidden bg-key rounded-3xl transition-shadow"
			class:ring-4={dragActive}
			class:ring-(--accent)={dragActive}
			on:click={(event) => {
				if (event.ctrlKey) return;
				fileInput.click();
			}}
			on:dragover={(event) => {
				event.preventDefault();
				if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
			}}
			on:drop={handleDrop}
			on:contextmenu={(event) => {
				event.preventDefault();
				if (instance.states[state].image_override) instance.states[state].image_override = null;
				// Support further resetting the base image to the manifest value as a migration path
				// for profiles where the base image and user override image were indistinguishable.
				else instance.states[state].image = instance.action.states[state]?.image ?? instance.action.icon;
			}}
			title={$t("instance_editor.image.hint")}
			aria-label={$t("instance_editor.image.hint")}
		>
			<canvas bind:this={canvas} class="w-full h-full" width={144} height={144} aria-label={$t("instance_editor.image.n", { n: state + 1 })} />
		</button>

		<div class="flex flex-col grow gap-2 min-w-0">
			<div class="flex flex-row items-center justify-between p-1 bg-neutral-700 rounded-2xl">
				<button
					on:click={() => adjustImageScale(-10)}
					class="w-10 h-9 text-lg hover:bg-neutral-600 transition-colors rounded-xl"
					title={$t("instance_editor.image.scale.decrease")}
					aria-label={$t("instance_editor.image.scale.decrease")}>−</button
				>
				<span class="font-medium tabular-nums">{instance.states[state].image_scale || 100}%</span>
				<button
					on:click={() => adjustImageScale(10)}
					class="w-10 h-9 text-lg hover:bg-neutral-600 transition-colors rounded-xl"
					title={$t("instance_editor.image.scale.increase")}
					aria-label={$t("instance_editor.image.scale.increase")}>+</button
				>
			</div>
			<label class="editor-button">
				<input type="color" bind:value={instance.states[state].background_colour} class="colour-input" />
				{$t("instance_editor.background")}
			</label>
			<label class="editor-button">
				<input
					bind:this={solidColourInput}
					type="color"
					class="colour-input"
					value="#fffffe"
					on:change={() => {
						const canvas = document.createElement("canvas");
						canvas.width = 1;
						canvas.height = 1;
						const context = canvas.getContext("2d");
						if (!context) return;
						context.fillStyle = solidColourInput.value;
						context.fillRect(0, 0, canvas.width, canvas.height);
						instance.states[state].image_override = canvas.toDataURL("image/png");
					}}
				/>
				{$t("instance_editor.solid_colour")}
			</label>
		</div>
		<input
			bind:this={fileInput}
			type="file"
			class="hidden"
			accept="image/*"
			on:change={async () => {
				if (!fileInput.files || fileInput.files.length == 0) return;
				const reader = new FileReader();

				reader.onload = async () => {
					let result = reader.result?.toString();
					if (result) {
						let resized = await resizeImage(result);
						if (resized) instance.states[state].image_override = resized;
						else instance.states[state].image_override = result;
					}
				};

				reader.readAsDataURL(fileInput.files[0]);
			}}
		/>
	</div>

	<div class="flex flex-col gap-2">
		<div class="flex flex-row justify-between items-center">
			<label for="editor-text" class="text-neutral-400">{$t("instance_editor.text")}</label>
			<label class="flex flex-row items-center gap-2 text-neutral-400">
				{$t("instance_editor.show")}
				<input type="checkbox" bind:checked={instance.states[state].show} class="w-5 h-5" id="editor-show" />
			</label>
		</div>
		<textarea
			bind:value={instance.states[state].text_override}
			placeholder={instance.states[state].text}
			rows="2"
			class="w-full px-4 py-2.5 bg-neutral-700 rounded-2xl resize-none"
			id="editor-text"
		/>
	</div>

	<div class="flex flex-col gap-2">
		<span class="text-neutral-400">{$t("instance_editor.alignment")}</span>
		<div class="grid grid-cols-3 gap-2" role="group" aria-label={$t("instance_editor.alignment")}>
			{#each ALIGNMENTS as alignment}
				{@const chosen = instance.states[state].alignment == alignment}
				<button
					class="flex justify-center h-16 p-2.5 rounded-2xl {chosen ? 'bg-(--accent)' : 'bg-neutral-700 hover:bg-neutral-600'}"
					class:items-start={alignment == "top"}
					class:items-center={alignment == "middle"}
					class:items-end={alignment == "bottom"}
					on:click={() => (instance.states[state].alignment = alignment)}
					title={$t(`instance_editor.alignment.${alignment}`)}
					aria-label={$t(`instance_editor.alignment.${alignment}`)}
					aria-pressed={chosen}
				>
					<span class="w-9 h-1.5 rounded-full {chosen ? 'bg-neutral-800' : 'bg-neutral-300'}"></span>
				</button>
			{/each}
		</div>
	</div>

	<div class="flex flex-col gap-2">
		<span class="text-neutral-400">{$t("instance_editor.colour")}</span>
		<div class="flex flex-row flex-wrap items-center gap-2" role="group" aria-label={$t("instance_editor.colour")}>
			{#each TEXT_COLOURS as colour}
				{@const chosen = instance.states[state].colour.toUpperCase() == colour}
				<button
					class="w-8 h-8 border border-neutral-500 rounded-full"
					class:ring-2={chosen}
					class:ring-offset-2={chosen}
					class:ring-neutral-200={chosen}
					class:ring-offset-neutral-900={chosen}
					style:background={colour}
					on:click={() => (instance.states[state].colour = colour)}
					aria-label={colour}
					aria-pressed={chosen}
				></button>
			{/each}
			<input type="color" bind:value={instance.states[state].colour} class="colour-input" id="editor-colour" aria-label={$t("instance_editor.colour")} />
		</div>
	</div>

	<div class="flex flex-row items-center gap-3">
		<label for="editor-size" class="shrink-0 text-neutral-400">{$t("instance_editor.font.size")}</label>
		<input type="range" min="6" max="48" bind:value={instance.states[state].size} class="grow min-w-0" aria-label={$t("instance_editor.font.size")} />
		<input type="number" bind:value={instance.states[state].size} class="w-16 h-10 px-2 text-center bg-neutral-700 rounded-xl" id="editor-size" />
	</div>

	<div class="flex flex-row gap-2">
		<input
			list="families"
			bind:value={instance.states[state].family}
			placeholder={$t("instance_editor.font.placeholder")}
			class="grow min-w-0 h-11 px-4 bg-neutral-700 rounded-2xl"
			id="editor-font"
			aria-label={$t("instance_editor.font")}
		/>
		<datalist id="families">
			<option value="Liberation Sans">Liberation Sans</option>
			<option value="Archivo Black">Archivo Black</option>
			<option value="Comic Neue">Comic Neue</option>
			<option value="Courier Prime">Courier Prime</option>
			<option value="Tinos">Tinos</option>
			<option value="Anton">Anton</option>
			<option value="Liberation Serif">Liberation Serif</option>
			<option value="Open Sans">Open Sans</option>
			<option value="Fira Sans">Fira Sans</option>
			<option disabled>──────────</option>
			{#each fonts as font}
				<option value={font}>{font}</option>
			{/each}
		</datalist>
		<div class="flex flex-row shrink-0 gap-1">
			<button class="style-button font-bold" class:chosen={bold} on:click={() => setStyle(!bold, italic)} aria-pressed={bold}>B</button>
			<button class="style-button italic" class:chosen={italic} on:click={() => setStyle(bold, !italic)} aria-pressed={italic}>I</button>
			<button
				class="style-button underline"
				class:chosen={instance.states[state].underline}
				on:click={() => (instance.states[state].underline = !instance.states[state].underline)}
				aria-pressed={instance.states[state].underline}>U</button
			>
		</div>
	</div>

	<div class="flex flex-row items-center gap-3">
		<label for="editor-outline" class="grow text-neutral-400">{$t("instance_editor.outline")}</label>
		<input type="color" bind:value={instance.states[state].stroke_colour} class="colour-input" id="editor-stroke" aria-label={$t("instance_editor.stroke")} />
		<input
			type="number"
			min="0"
			bind:value={instance.states[state].stroke_size}
			class="w-16 h-10 px-2 text-center bg-neutral-700 rounded-xl"
			id="editor-outline"
		/>
	</div>
</div>

<style>
	.editor-button {
		display: flex;
		align-items: center;
		gap: 0.625rem;
		height: 2.25rem;
		padding-inline: 0.5rem;
		border-radius: 0.875rem;
		background: var(--color-neutral-700);
		font-size: 0.875rem;
		cursor: pointer;
	}

	.colour-input {
		flex-shrink: 0;
		width: 2rem;
		height: 1.5rem;
		border-radius: 0.5rem;
		background: none;
	}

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
