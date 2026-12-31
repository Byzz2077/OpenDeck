<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { ActionState } from "$lib/ActionState";

	import Pencil from "phosphor-svelte/lib/Pencil";
	import Trash from "phosphor-svelte/lib/Trash";
	import FontField from "./FontField.svelte";
	import Switch from "./Switch.svelte";

	import { t } from "$lib/i18n";
	import { keyPanelMode, type KeyPanelMode } from "$lib/keyPanel";
	import { CanvasLock, renderImage, resizeImage } from "$lib/rendererHelper";

	import { invoke } from "@tauri-apps/api/core";
	import { getCurrentWebview } from "@tauri-apps/api/webview";
	import { message } from "@tauri-apps/plugin-dialog";
	import { createEventDispatcher, onMount } from "svelte";

	export let instance: ActionInstance;
	export let place: string;

	const dispatch = createEventDispatcher<{ remove: void }>();

	/** The same limit is used for files that are dropped on Linux. */
	const MAX_IMAGE_SIZE = 100 * 1024 * 1024;
	const ALIGNMENTS = ["top", "middle", "bottom"] as const;
	const TEXT_COLOURS = ["#FFFFFF", "#FFD84A", "#FF9EC4", "#7CC8FF", "#7FE0B8", "#FF9A94", "#000000"];

	let index = instance.current_state;
	$: if (index >= instance.states.length) index = 0;
	$: state = instance.states[index];
	$: bold = state.style.includes("Bold");
	$: italic = state.style.includes("Italic");
	$: wide = instance.context.split(".").at(-3) == "Infobar";

	// Plugins change the state as well, so it is only sent to the backend when it is edited here.
	function edit(changes: Partial<ActionState>, i: number = index) {
		instance.states[i] = { ...instance.states[i], ...changes };
		invoke("set_state", { context: instance.context, index: i, state: instance.states[i] });
	}

	function setTitle(title: string) {
		edit({ text_override: title || null, show: state.show || title != "" });
	}

	function setStyle(newBold: boolean, newItalic: boolean) {
		edit({ style: newBold && newItalic ? "Bold Italic" : newBold ? "Bold" : newItalic ? "Italic" : "Regular" });
	}

	function setNumber(key: "size" | "stroke_size", input: HTMLInputElement) {
		const value = input.valueAsNumber;
		if (Number.isInteger(value) && value >= parseInt(input.min) && value <= parseInt(input.max)) edit({ [key]: value });
	}

	function toggle(mode: KeyPanelMode) {
		$keyPanelMode = $keyPanelMode == mode ? "settings" : mode;
	}

	let fileInput: HTMLInputElement;

	function adjustImageScale(delta: number) {
		edit({ image_scale: Math.max(10, Math.min(200, (state.image_scale || 100) + delta)) });
	}

	// Converting a long animation takes a while.
	let preparing = false;

	async function setImage(read: () => Promise<string>) {
		if (preparing) return;
		preparing = true;
		// Another state or key may be selected in the meantime.
		const target = { context: instance.context, index };
		try {
			const image = await read();
			// Only keys have displays that are fast enough. The animation is written by the backend, as it can be large.
			const mayMove = !wide && /^data:image\/(gif|webp|a?png);/.test(image);
			if (mayMove && (await invoke<boolean>("set_animated_picture", { ...target, image }))) return;
			const resized = (await resizeImage(image)) ?? image;
			if (instance.context == target.context && instance.states[target.index]) edit({ image_override: resized }, target.index);
		} catch (error: any) {
			message(String(error?.message ?? error), { title: $t("instance_editor.image.failed"), buttons: { ok: $t("dialog.ok") } });
		} finally {
			preparing = false;
		}
	}

	function setImageFromFile(file: File | undefined) {
		if (!file?.type.startsWith("image/")) return;
		setImage(() => {
			if (file.size > MAX_IMAGE_SIZE) throw new Error($t("instance_editor.image.too_large", { size: MAX_IMAGE_SIZE / 1024 / 1024 }));
			return new Promise((resolve, reject) => {
				const reader = new FileReader();
				reader.onload = () => resolve(reader.result as string);
				reader.onerror = () => reject(reader.error);
				reader.readAsDataURL(file);
			});
		});
	}

	function setImageFromPath(path: string) {
		setImage(() => invoke<string>("read_image_file", { path }));
	}

	function setImageFromColour(colour: string) {
		const canvas = Object.assign(document.createElement("canvas"), { width: 1, height: 1 });
		const context = canvas.getContext("2d");
		if (!context) return;
		context.fillStyle = colour;
		context.fillRect(0, 0, 1, 1);
		edit({ image_override: canvas.toDataURL("image/png") });
	}

	function resetImage() {
		if (state.image_override) edit({ image_override: null });
		// Support further resetting the base image to the manifest value as a migration path
		// for profiles where the base image and user override image were indistinguishable.
		else edit({ image: instance.action.states[index]?.image ?? instance.action.icon });
	}

	let dragActive = false;

	// WebKitGTK doesn't expose dropped files to the frontend, so Tauri's native drag and drop is enabled on Linux only,
	// as it prevents HTML5 drag and drop from working on other platforms. The position is already in CSS pixels on Linux.
	function isOverIcon(position: { x: number; y: number }) {
		return !!document.elementFromPoint(position.x, position.y)?.closest("[data-drop-icon]");
	}

	onMount(() => {
		let destroyed = false;
		let unlisten: (() => void) | undefined;
		getCurrentWebview()
			.onDragDropEvent(({ payload }) => {
				if (payload.type == "leave") {
					dragActive = false;
				} else if (payload.type == "over") {
					dragActive = isOverIcon(payload.position);
				} else if (payload.type == "drop") {
					dragActive = false;
					if (isOverIcon(payload.position) && payload.paths?.length) setImageFromPath(payload.paths[0]);
				}
			})
			.then((stop) => {
				if (destroyed) stop();
				else unlisten = stop;
			});
		return () => {
			destroyed = true;
			unlisten?.();
		};
	});

	let canvas: HTMLCanvasElement;
	const lock = new CanvasLock();
	$: if (canvas) render(state, instance.action.states[index]?.image ?? instance.action.icon);
	async function render(state: ActionState, fallback: string) {
		const unlock = await lock.lock();
		try {
			await renderImage(canvas, null, state, fallback, false, false, true, false, false, 0);
		} finally {
			unlock();
		}
	}
</script>

<div class="flex flex-col grow gap-4 min-h-0 text-neutral-200">
	<div class="flex shrink-0 gap-4 {wide ? 'flex-col' : 'flex-row'}">
		<button
			data-drop-icon
			class="relative shrink-0 overflow-hidden bg-key transition-shadow {wide ? 'w-full rounded-2xl' : 'w-30 h-30 rounded-[1.75rem]'}"
			class:ring-4={dragActive || $keyPanelMode == "picture"}
			class:ring-(--accent)={dragActive || $keyPanelMode == "picture"}
			on:click={() => toggle("picture")}
			on:dragover={(event) => {
				event.preventDefault();
				if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
			}}
			on:drop|preventDefault={(event) => setImageFromFile(event.dataTransfer?.files?.[0])}
			on:contextmenu|preventDefault={resetImage}
			title={$t("instance_editor.image")}
			aria-label={$t("instance_editor.image")}
			aria-pressed={$keyPanelMode == "picture"}
		>
			{#if wide}
				<canvas bind:this={canvas} class="block w-full" width={496} height={116} />
			{:else}
				<canvas bind:this={canvas} class="block w-full h-full" width={240} height={240} />
			{/if}
			{#if preparing}
				<span class="absolute inset-0 grid place-items-center bg-black/60" role="status" aria-label={$t("instance_editor.image.preparing")}>
					<span class="w-8 h-8 border-4 border-neutral-500 border-t-neutral-200 rounded-full animate-spin"></span>
				</span>
			{/if}
			<span class="absolute right-2 bottom-2 grid place-items-center w-7 h-7 bg-neutral-200 text-neutral-800 rounded-full" aria-hidden="true">
				<Pencil size="15" weight="bold" />
			</span>
		</button>

		<div class="flex flex-col grow justify-between gap-2 min-w-0">
			<div class="flex flex-row items-center justify-between text-neutral-400">
				<span>{place}</span>
				<button
					class="-my-1.5 -mr-1.5 p-2 text-red-400 hover:bg-neutral-700 transition-colors rounded-xl"
					on:click={() => dispatch("remove")}
					title={$t("key.delete")}
					aria-label={$t("key.delete")}
				>
					<Trash size="18" />
				</button>
			</div>
			<textarea
				value={state.text_override ?? ""}
				on:input={(event) => setTitle(event.currentTarget.value)}
				placeholder={(state.show && state.text.trim()) || $t("instance_editor.title.placeholder")}
				rows={state.text_override?.includes("\n") ? 2 : 1}
				class="shrink-0 w-full px-3.5 py-2 font-semibold leading-snug bg-neutral-700 rounded-xl resize-none"
				spellcheck="false"
				aria-label={$t("instance_editor.title")}
			/>
			<button
				class="self-start h-8 px-3.5 text-sm font-semibold rounded-full transition-colors {$keyPanelMode == 'text'
					? 'bg-(--accent) text-neutral-800'
					: 'bg-neutral-700 hover:bg-neutral-600'}"
				on:click={() => toggle("text")}
				aria-pressed={$keyPanelMode == "text"}
			>
				{$t("instance_editor.text_style")}
			</button>
		</div>
	</div>

	{#if instance.states.length > 1}
		<div class="flex flex-row shrink-0 gap-1 p-1 bg-neutral-700 rounded-2xl" role="group" aria-label={$t("instance_editor.state")}>
			{#each instance.states as _, i}
				<button
					class="grow h-9 px-2 font-medium rounded-xl {index == i ? 'bg-neutral-200 text-neutral-800' : ''}"
					on:click={() => (index = i)}
					aria-pressed={index == i}
				>
					{instance.states.length > 3 ? i + 1 : $t("instance_editor.state.n", { n: i + 1 })}
				</button>
			{/each}
		</div>
	{/if}

	{#if $keyPanelMode == "picture"}
		<div class="flex flex-col grow gap-3 pb-2 panel-scroll">
			<div class="grid grid-cols-2 gap-2">
				<button class="popup-button" disabled={preparing} on:click={() => fileInput.click()}>{$t("instance_editor.image.choose")}</button>
				<button class="popup-button" disabled={preparing} on:click={resetImage}>{$t("instance_editor.image.default")}</button>
			</div>
			<p class="text-sm text-neutral-400">{$t("instance_editor.image.hint")}</p>
			<div class="flex flex-row items-center justify-between gap-3">
				<span class="text-neutral-400">{$t("instance_editor.image.scale")}</span>
				<div class="flex flex-row items-center w-40 p-1 bg-neutral-700 rounded-2xl">
					<button
						on:click={() => adjustImageScale(-10)}
						class="w-10 h-9 text-lg hover:bg-neutral-600 transition-colors rounded-xl"
						title={$t("instance_editor.image.scale.decrease")}
						aria-label={$t("instance_editor.image.scale.decrease")}>−</button
					>
					<span class="grow text-center font-medium tabular-nums">{state.image_scale || 100}%</span>
					<button
						on:click={() => adjustImageScale(10)}
						class="w-10 h-9 text-lg hover:bg-neutral-600 transition-colors rounded-xl"
						title={$t("instance_editor.image.scale.increase")}
						aria-label={$t("instance_editor.image.scale.increase")}>+</button
					>
				</div>
			</div>
			<label class="flex flex-row items-center justify-between h-9 text-neutral-400 cursor-pointer">
				{$t("instance_editor.background")}
				<input
					type="color"
					value={state.background_colour.slice(0, 7)}
					on:input={(event) => edit({ background_colour: event.currentTarget.value })}
					class="colour-input"
				/>
			</label>
			<label class="flex flex-row items-center justify-between h-9 text-neutral-400 cursor-pointer">
				{$t("instance_editor.solid_colour")}
				<input type="color" value="#fffffe" on:change={(event) => setImageFromColour(event.currentTarget.value)} class="colour-input" />
			</label>
			<input
				bind:this={fileInput}
				type="file"
				class="hidden"
				accept="image/*"
				on:change={() => {
					setImageFromFile(fileInput.files?.[0]);
					fileInput.value = "";
				}}
			/>
		</div>
	{:else if $keyPanelMode == "text"}
		<div class="flex flex-col grow gap-4 pb-2 panel-scroll">
			<div class="grid grid-cols-3 gap-2" role="group" aria-label={$t("instance_editor.alignment")}>
				{#each ALIGNMENTS as alignment}
					{@const chosen = state.alignment == alignment}
					<button
						class="flex justify-center h-14 p-2.5 rounded-2xl {chosen ? 'bg-(--accent)' : 'bg-neutral-700 hover:bg-neutral-600'}"
						class:items-start={alignment == "top"}
						class:items-center={alignment == "middle"}
						class:items-end={alignment == "bottom"}
						on:click={() => edit({ alignment })}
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
						on:click={() => edit({ colour })}
						aria-label={colour}
						aria-pressed={chosen}
					></button>
				{/each}
				<input
					type="color"
					value={state.colour.slice(0, 7)}
					on:input={(event) => edit({ colour: event.currentTarget.value })}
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
				<FontField value={state.family} on:change={({ detail }) => edit({ family: detail })} />
				<div class="flex flex-row shrink-0 gap-1">
					<button class="style-button font-bold" class:chosen={bold} on:click={() => setStyle(!bold, italic)} aria-pressed={bold}>B</button>
					<button class="style-button italic" class:chosen={italic} on:click={() => setStyle(bold, !italic)} aria-pressed={italic}>I</button>
					<button
						class="style-button underline"
						class:chosen={state.underline}
						on:click={() => edit({ underline: !state.underline })}
						aria-pressed={state.underline}>U</button
					>
				</div>
			</div>

			<div class="flex flex-row items-center gap-3">
				<label for="editor-outline" class="grow text-neutral-400">{$t("instance_editor.outline")}</label>
				<input
					type="color"
					value={state.stroke_colour.slice(0, 7)}
					on:input={(event) => edit({ stroke_colour: event.currentTarget.value })}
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

			<Switch label={$t("instance_editor.show")} checked={state.show} on:change={({ detail }) => edit({ show: detail })} />
		</div>
	{/if}
</div>

<style>
	.colour-input {
		flex-shrink: 0;
		width: 2.25rem;
		height: 1.75rem;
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
