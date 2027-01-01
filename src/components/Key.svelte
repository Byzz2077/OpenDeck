<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { ActionState } from "$lib/ActionState";
	import type { Context } from "$lib/Context";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Clipboard from "phosphor-svelte/lib/Clipboard";
	import Copy from "phosphor-svelte/lib/Copy";
	import Pencil from "phosphor-svelte/lib/Pencil";
	import Trash from "phosphor-svelte/lib/Trash";
	import Warning from "phosphor-svelte/lib/Warning";
	import InstanceEditor from "./InstanceEditor.svelte";

	import { listenWhileMounted } from "$lib/events";
	import { t } from "$lib/i18n";
	import { describeInstance, isSameSlot, keyPanelMode, LOOK_TARGET, parseContext } from "$lib/keyPanel";
	import { portal } from "$lib/portal";
	import { hasMissingProfile } from "$lib/profileLinks";
	import { profileLists } from "$lib/profileLists";
	import { copiedItem, inspectedInstance, inspectedParentAction, openContextMenu } from "$lib/propertyInspector";
	import { CanvasLock, clearCanvas, renderImage } from "$lib/rendererHelper";
	import { settings } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { createEventDispatcher, tick } from "svelte";

	/** Fires "clear" when the instance was removed from the slot. */
	const dispatch = createEventDispatcher<{ clear: void }>();

	export let context: Context | null;
	export let label: string = "";
	/** Name of the slot in the key panel. */
	export let place: string = "";
	export let tabindex: number = 0;
	export let role: string = "gridcell";

	// One-way binding for slot data.
	export let inslot: ActionInstance | null;
	let slot: ActionInstance | null;
	let lastInslot: ActionInstance | null | undefined;
	const update = (inslot: ActionInstance | null) => {
		if (inslot === lastInslot) return;
		if (inslot && context && inslot.context.split(".")[0] != context.device) return;
		lastInslot = inslot;
		slot = inslot;
	};
	$: update(inslot);

	export let active: boolean = true;
	export let scale: number = 1;
	export let isTouchPoint: boolean = false;
	let pressed: boolean = false;

	let state: ActionState | undefined;
	$: {
		if (!slot) {
			state = undefined;
		} else {
			state = slot.states[slot.current_state];
		}
	}

	listenWhileMounted<{ context: string; contents: ActionInstance | null }>("update_state", (payload) => {
		if (payload.context == slot?.context) slot = payload.contents;
	});

	listenWhileMounted<{ context: Context; pressed: boolean }>("key_moved", (payload) => {
		// The profile is not compared, as it may have changed between pressing the key and releasing it.
		const { device, controller, position } = payload.context;
		if (context?.device == device && context.controller == controller && context.position == position) pressed = payload.pressed;
	});

	function select(event: MouseEvent | KeyboardEvent) {
		if (event instanceof MouseEvent && event.ctrlKey) return;
		$openContextMenu = null;
		if (!slot) {
			$inspectedInstance = context;
			return;
		}
		if (slot.action.uuid == "opendeck.multiaction" || slot.action.uuid == "opendeck.toggleaction") {
			$inspectedParentAction = context;
		} else {
			$inspectedInstance = slot.context;
		}
	}

	function onfocus() {
		$openContextMenu = null;
		if (!slot) {
			$inspectedInstance = context;
			return;
		}
		if (slot.action.uuid != "opendeck.multiaction" && slot.action.uuid != "opendeck.toggleaction") {
			$inspectedInstance = slot.context;
		} else {
			$inspectedInstance = context;
		}
	}

	let contextMenuEl: HTMLDivElement;
	async function contextMenu(event: MouseEvent | KeyboardEvent) {
		event.preventDefault();
		if (!active || !context) return;
		const rect = canvas.getBoundingClientRect();
		let x = event instanceof MouseEvent && event.x ? event.x : rect.left;
		let y = event instanceof MouseEvent && event.y ? event.y : rect.bottom;
		$openContextMenu = { context, x, y };
		await tick();
		contextMenuEl?.querySelector("button")?.focus();
	}

	$: inspected = active && context != null && $inspectedInstance != null && isSameSlot(parseContext($inspectedInstance).context, context);

	function edit() {
		$openContextMenu = null;
		if (!slot) return;
		$inspectedInstance = slot.context;
		$keyPanelMode = "text";
	}

	function copy() {
		$openContextMenu = null;
		if (!context || !slot) return;
		copiedItem.set({ type: "instance", source: context });
	}

	export let handlePaste: ((item: CopiedItem, destination: Context) => Promise<void>) | undefined = undefined;
	async function paste() {
		$openContextMenu = null;
		if (!$copiedItem || !context || !handlePaste) return;
		await handlePaste($copiedItem, context);
		await tick();
		$inspectedInstance = `${context.device}.${context.profile}.${context.controller}.${context.position}.0`;
	}

	async function clear() {
		$openContextMenu = null;
		if (!slot) return;
		if ($inspectedParentAction) {
			$inspectedParentAction = null;
			await tick();
		}
		await invoke("remove_instance", { context: slot.context });
		slot = null;
		dispatch("clear");
		await tick();
		$inspectedInstance = context;
	}

	let showAlert: boolean = false;
	let showOk: boolean = false;
	let timeouts: number[] = [];
	listenWhileMounted<string>("show_alert", (context) => {
		if (!slot || context != slot.context) return;
		timeouts.forEach(clearTimeout);
		showOk = false;
		showAlert = true;
		timeouts.push(setTimeout(() => (showAlert = false), 1.5e3));
	});
	listenWhileMounted<string>("show_ok", (context) => {
		if (!slot || context != slot.context) return;
		timeouts.forEach(clearTimeout);
		showAlert = false;
		showOk = true;
		timeouts.push(setTimeout(() => (showOk = false), 1.5e3));
	});

	let canvas: HTMLCanvasElement;
	let lock = new CanvasLock();
	export let size = 144;
	// Canvas resolution defaults to a square `size`, but rectangular controllers (e.g. the Neo's infobar) can override this.
	export let width: number = size;
	export let height: number = size;

	const BORDER = 3 * 2;
	const OUTER_SIZE = 132;
	const TOUCHPOINT_HEIGHT = 76;
	// Touch points have no display, so they are shown as a labelled bar instead of a square key.
	$: canvasStyle = isTouchPoint
		? `width: ${size + BORDER}px; height: ${TOUCHPOINT_HEIGHT}px; margin: 0 ${-(size + BORDER - OUTER_SIZE) / 2}px;`
		: `margin: ${-(size + BORDER - OUTER_SIZE) / 2}px;`;
	// Other settings change often, such as the brightness, and must not draw every key again.
	$: rotation = $settings?.rotation ?? 0;
	$: if (canvas) draw(slot, { slot: active ? context : null, showOk, showAlert, pressed, rotation });

	let latestDraw = 0;
	async function draw(instance: ActionInstance | null, options: Parameters<typeof renderImage>[3]) {
		const id = ++latestDraw;
		// Plugins may replace the instance while an earlier image is still being drawn.
		instance = structuredClone(instance);
		const unlock = await lock.lock();
		try {
			// Only the latest one matters if the key has changed several times in the meantime.
			if (id != latestDraw) return;
			const state = instance?.states[instance.current_state];
			if (instance && state) {
				await renderImage(canvas, state, instance.action.states[instance.current_state]?.image ?? instance.action.icon, options);
			} else if (!instance) {
				if (canvas) clearCanvas(canvas);
				if (options?.slot) await invoke("update_image", { context: options.slot, image: null, temporary: false });
			}
		} finally {
			unlock();
		}
	}

	// Keys with an action are drawn when the profile has been loaded again, but nothing changes for empty ones.
	listenWhileMounted("rerender_images", () => {
		if (!slot && active) draw(null, { slot: context });
	});

	async function triggerVirtualPress() {
		if (!active || !context || !slot) return;
		await invoke("trigger_virtual_press", { context });
	}

	$: touchPointLabel = slot ? describeInstance(slot, context?.profile, $profileLists[context?.device ?? ""] ?? [], $t) : "";

	$: isMissing = slot != null && context != null && hasMissingProfile(slot, context.device, $profileLists);

	$: accessibleLabel =
		label +
		(slot ? ": " + slot.action.name + (state?.show && (state?.text_override || state?.text) ? " - " + (state.text_override || state.text) : "") : "") +
		(isMissing ? `. ${$t("profile_switch.missing")}` : "");
</script>

<div class="relative" style={`transform: scale(${(112 /* desired inner size */ / size) * scale});`}>
	<canvas
		bind:this={canvas}
		class="relative bg-key border-3 border-key rounded-3xl outline-none outline-4 outline-offset-4 outline-(--accent)"
		style={canvasStyle}
		class:outline-solid={inspected}
		class:rounded-full!={context?.controller == "Encoder"}
		class:rounded-lg!={context?.controller == "Infobar"}
		{width}
		{height}
		draggable={slot != null}
		{tabindex}
		{role}
		aria-label={accessibleLabel}
		on:dragstart
		on:dragover
		on:drop
		on:click|stopPropagation={select}
		on:dblclick|stopPropagation={triggerVirtualPress}
		on:keydown={(e) => {
			if (!active || !context) return;
			if (e.key == "Enter") select(e);
			else if (e.key == "F2") edit();
			else if ((e.ctrlKey || e.metaKey) && e.key == "c") copy();
			else if ((e.ctrlKey || e.metaKey) && e.key == "v") paste();
			else if (e.key == "Delete") clear();
			else if (e.key == "ContextMenu" || (e.shiftKey && e.key == "F10")) contextMenu(e);
		}}
		on:keyup|stopPropagation={(e) => {
			if (!active || !context) return;
			if (e.key == " ") select(e);
		}}
		on:focus={onfocus}
		on:contextmenu={contextMenu}
	/>
	{#if isTouchPoint}
		<div
			class="absolute left-[-9px] top-0 flex justify-center items-center w-[150px] h-full px-2 text-center text-lg leading-tight font-semibold text-neutral-200 bg-deck-touch rounded-3xl pointer-events-none"
			aria-hidden="true"
		>
			{#if slot}
				<span class="line-clamp-2">{touchPointLabel}</span>
			{:else}
				<span class="w-1/3 border-t-4 border-neutral-500"></span>
			{/if}
		</div>
	{/if}
	{#if isMissing}
		<span
			class="absolute top-1 right-1 grid place-items-center w-9 h-9 bg-yellow-400 text-neutral-900 rounded-full shadow-lg pointer-events-none"
			aria-hidden="true"
		>
			<Warning size="24" weight="bold" />
		</span>
	{/if}
</div>

{#if $openContextMenu && $openContextMenu?.context == context}
	<div
		bind:this={contextMenuEl}
		use:portal={"body"}
		class="absolute w-32 font-semibold text-sm text-neutral-300 bg-neutral-700 border border-neutral-600 rounded-lg divide-y divide-neutral-600! z-10"
		style={`left: ${$openContextMenu.x}px; top: ${$openContextMenu.y}px;`}
	>
		{#if !slot}
			<button class="flex flex-row items-center w-full p-2 hover:bg-neutral-600 transition-colors rounded-lg cursor-pointer" on:click|stopPropagation={paste}>
				<Clipboard size="18" class="text-neutral-300" />
				<span class="ml-2">{$t("key.paste")}</span>
			</button>
		{:else}
			<button class="flex flex-row items-center w-full p-2 hover:bg-neutral-600 transition-colors rounded-t-lg cursor-pointer" on:click|stopPropagation={edit}>
				<Pencil size="18" class="text-neutral-300" />
				<span class="ml-2">{$t("key.edit")}</span>
			</button>
			<button class="flex flex-row items-center w-full p-2 hover:bg-neutral-600 transition-colors cursor-pointer" on:click|stopPropagation={copy}>
				<Copy size="18" class="text-neutral-300" />
				<span class="ml-2">{$t("key.copy")}</span>
			</button>
			<button class="flex flex-row items-center w-full p-2 hover:bg-neutral-600 transition-colors rounded-b-lg cursor-pointer" on:click|stopPropagation={clear}>
				<Trash size="18" class="text-red-400" />
				<span class="ml-2">{$t("key.delete")}</span>
			</button>
		{/if}
	</div>
{/if}

{#if slot && inspected}
	<div use:portal={`#${LOOK_TARGET}`} class="flex flex-col grow min-h-0">
		{#key slot.action.uuid}
			<InstanceEditor bind:instance={slot} {place} on:remove={clear} />
		{/key}
	</div>
{/if}
