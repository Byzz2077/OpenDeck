<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { ActionState } from "$lib/ActionState";

	import Pencil from "phosphor-svelte/lib/Pencil";
	import Trash from "phosphor-svelte/lib/Trash";
	import KeyImage from "./KeyImage.svelte";
	import PictureFrame from "./PictureFrame.svelte";
	import TextStyleEditor from "./TextStyleEditor.svelte";

	import { showError } from "$lib/dialogs";
	import { t } from "$lib/i18n";
	import { keyPanelMode, type KeyPanelMode } from "$lib/keyPanel";
	import { colourPicture, MAX_PICTURE_FILE_SIZE, readPicture } from "$lib/pictures";
	import { resizeImage } from "$lib/rendererHelper";

	import { invoke } from "@tauri-apps/api/core";
	import { getCurrentWebview } from "@tauri-apps/api/webview";
	import { createEventDispatcher, onMount } from "svelte";

	export let instance: ActionInstance;
	export let place: string;

	const dispatch = createEventDispatcher<{ remove: void }>();

	/** A new picture fills the key, wherever the previous one was moved to. */
	const CENTRED = { image_scale: 100, image_x: 0, image_y: 0 };

	let index = instance.current_state;
	$: if (index >= instance.states.length) index = 0;
	$: state = instance.states[index];
	$: defaultImage = instance.action.states[index]?.image ?? instance.action.icon;
	$: wide = instance.context.split(".").at(-3) == "Infobar";

	// Plugins change the state as well, so it is only sent to the backend when it is edited here.
	function edit(changes: Partial<ActionState>, i: number = index) {
		instance.states[i] = { ...instance.states[i], ...changes };
		invoke("set_state", { context: instance.context, index: i, state: instance.states[i] });
	}

	function setTitle(title: string) {
		edit({ text_override: title || null, show: state.show || title != "" });
	}

	function toggle(mode: KeyPanelMode) {
		$keyPanelMode = $keyPanelMode == mode ? "settings" : mode;
	}

	let fileInput: HTMLInputElement;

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
			if (instance.context == target.context && instance.states[target.index]) edit({ image_override: resized, ...CENTRED }, target.index);
		} catch (error) {
			showError($t("instance_editor.image.failed"), error);
		} finally {
			preparing = false;
		}
	}

	function setImageFromFile(file: File | undefined) {
		if (!file?.type.startsWith("image/")) return;
		setImage(() => {
			if (file.size > MAX_PICTURE_FILE_SIZE) throw new Error($t("instance_editor.image.too_large", { size: MAX_PICTURE_FILE_SIZE / 1024 / 1024 }));
			return readPicture(file);
		});
	}

	function setImageFromPath(path: string) {
		setImage(() => invoke<string>("read_image_file", { path }));
	}

	function setImageFromColour(colour: string) {
		const picture = colourPicture(colour);
		if (picture) edit({ image_override: picture, ...CENTRED });
	}

	function resetImage() {
		if (state.image_override) edit({ image_override: null, ...CENTRED });
		// Support further resetting the base image to the manifest value as a migration path
		// for profiles where the base image and user override image were indistinguishable.
		else edit({ image: defaultImage, ...CENTRED });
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
			<KeyImage {instance} {index} {wide} />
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
			<PictureFrame
				{state}
				{wide}
				fallback={defaultImage}
				on:move={({ detail }) => (instance.states[index] = { ...state, ...detail })}
				on:done={() => edit({})}
			/>
			<div class="grid grid-cols-2 gap-2">
				<button class="popup-button" disabled={preparing} on:click={() => fileInput.click()}>{$t("instance_editor.image.choose")}</button>
				<button class="popup-button" disabled={preparing} on:click={resetImage}>{$t("instance_editor.image.default")}</button>
			</div>
			<p class="text-sm text-neutral-400">{$t("instance_editor.image.hint")}</p>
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
		<TextStyleEditor {state} on:change={({ detail }) => edit(detail)} />
	{/if}
</div>
