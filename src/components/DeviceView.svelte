<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Key from "./Key.svelte";

	import { deckLayout, type Slot } from "$lib/deckLayout";
	import { t } from "$lib/i18n";
	import { describeSlot, slotsOf } from "$lib/keyPanel";
	import { inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { deckScale } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { tick } from "svelte";

	export let device: DeviceInfo;
	export let profile: Profile;
	export let selectedDevice: string;

	type UpdateStateEvent = { context: string; contents: ActionInstance | null };
	type InstanceRequest = () => Promise<ActionInstance | null>;

	// Creating or moving an instance sends willAppear to its plugin before the backend replies.
	// If the plugin sets its image or title straight away, that update_state event can arrive first,
	// and the reply still holds the instance as it was before the change. Prefer the newest update_state,
	// except for requests that read the instance again before they reply.
	async function withLatestState(destination: Context, request: InstanceRequest, preferResponse = false): Promise<ActionInstance | null> {
		const target = `${destination.device}.${destination.profile}.${destination.controller}.${destination.position}.0`;
		let latest: ActionInstance | null = null;

		const unlisten = await listen<UpdateStateEvent>("update_state", ({ payload }) => {
			if (payload.context == target) latest = payload.contents;
		});

		try {
			const response = await request();
			return response && latest && !preferResponse ? latest : response;
		} finally {
			unlisten();
		}
	}

	function setSlot({ device: id, profile: profileId, controller, position }: Context, instance: ActionInstance | null) {
		// Another profile may have been opened while the backend was busy.
		if (device.id != id || profile.id != profileId) return;
		slotsOf(profile, controller)[position] = instance;
		profile = profile;
	}

	async function createInstance(destination: Context, action: Action) {
		if (slotsOf(profile, destination.controller)[destination.position]) return;
		setSlot(destination, await withLatestState(destination, () => invoke("create_instance", { context: destination, action })));
	}

	/** Moves or copies an instance. Nothing happens if it can't be used there, or if the destination is not empty. */
	async function moveInstance(source: Context, destination: Context, retain: boolean) {
		const moved = await withLatestState(destination, () => invoke("move_instance", { source, destination, retain }));
		if (!moved) return;
		setSlot(destination, moved);
		if (!retain) setSlot(source, null);
	}

	function handleDragStart({ dataTransfer }: DragEvent, { controller, position }: Slot) {
		if (!dataTransfer) return;
		dataTransfer.effectAllowed = "move";
		dataTransfer.setData("controller", controller);
		dataTransfer.setData("position", position.toString());
	}

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (!event.dataTransfer) return;
		if (event.dataTransfer.types.includes("action")) event.dataTransfer.dropEffect = "copy";
		else if (event.dataTransfer.types.includes("controller")) event.dataTransfer.dropEffect = "move";
	}

	async function handleDrop({ dataTransfer }: DragEvent, destination: Context) {
		const action = dataTransfer?.getData("action");
		const controller = dataTransfer?.getData("controller");
		if (action) await createInstance(destination, JSON.parse(action));
		else if (controller) await moveInstance({ ...destination, controller, position: parseInt(dataTransfer!.getData("position")) }, destination, false);
	}

	async function handlePaste(item: CopiedItem, destination: Context) {
		if (item.type == "action") await createInstance(destination, item.action);
		else await moveInstance(item.source, destination, true);
	}

	/** Adds an action to a slot, in place of the one it has, and selects it. */
	export async function addAction(action: Action, destination: Context) {
		if (!action.controllers.includes(destination.controller)) return;
		const replace = slotsOf(profile, destination.controller)[destination.position] != null;
		if (replace) {
			// The property inspector of the previous action has to go first, as the new instance has the same context.
			setSlot(destination, null);
			$inspectedInstance = destination;
			await tick();
		}
		const create: InstanceRequest = () => invoke(replace ? "replace_instance" : "create_instance", { context: destination, action });
		const created = await withLatestState(destination, create, replace);
		setSlot(destination, created);
		if (created) $inspectedInstance = created.context;
	}

	// The deck grows and shrinks to fit the space it is given.
	const KEY_SIZE = 132;
	const TOUCHPOINT_ROW_HEIGHT = 92;
	const DECK_PADDING = 24;
	const MIN_ZOOM = 0.5;
	const MAX_ZOOM = 1.5;
	let availableWidth = 0;
	let availableHeight = 0;
	$: deckWidth = Math.max(device.columns, device.encoders) * KEY_SIZE + DECK_PADDING * 2;
	$: deckHeight = (device.rows + Math.min(device.encoders, 1)) * KEY_SIZE + (device.touchpoints > 0 ? TOUCHPOINT_ROW_HEIGHT : 0) + DECK_PADDING * 2;
	$: fit = Math.min((availableWidth - 48) / deckWidth, (availableHeight - 32) / deckHeight, MAX_ZOOM);
	$: zoom = Math.max(Math.min(fit, Math.max(fit * $deckScale, MIN_ZOOM)), MIN_ZOOM);

	// The slots only change with the device or the profile, and not each time something in the profile is edited, as all keys would be
	// drawn and sent to the device again.
	$: profileId = profile.id;
	$: layout = deckLayout(device);
	$: describe = (slot: Slot) => {
		const context: Context = { device: device.id, profile: profileId, ...slot };
		return { context, place: describeSlot(context, device, $t) };
	};
	$: keyRows = layout.keys.map((row, r) =>
		row.map((slot, c) => ({ ...describe(slot), label: `${$t("device_view.key")} ${String.fromCharCode(65 + r)}${c + 1}` })),
	);
	$: encoders = layout.encoders.map(describe);
	$: bottom = layout.bottom.map(describe);
	$: keySize = device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144;

	// Only one slot can be reached with Tab. The arrow keys move between them, in rows of different lengths.
	let focused = 0;
	$: rowLengths = [...layout.keys, layout.encoders, layout.bottom].map((row) => row.length).filter((length) => length > 0);

	function neighbour(key: string): number | undefined {
		let row = 0;
		let start = 0;
		while (focused >= start + rowLengths[row]) start += rowLengths[row++];
		const column = focused - start;
		const end = start + rowLengths[row] - 1;
		switch (key) {
			case "ArrowRight":
				return Math.min(focused + 1, end);
			case "ArrowLeft":
				return Math.max(focused - 1, start);
			case "ArrowDown":
				return row + 1 < rowLengths.length ? end + 1 + Math.min(column, rowLengths[row + 1] - 1) : focused;
			case "ArrowUp":
				return row > 0 ? start - rowLengths[row - 1] + Math.min(column, rowLengths[row - 1] - 1) : focused;
			case "Home":
				return start;
			case "End":
				return end;
		}
	}

	const cellsOf = (grid: EventTarget | null) => [...(grid as HTMLElement).querySelectorAll<HTMLElement>("[role='gridcell']")];

	function handleGridKeydown(event: KeyboardEvent) {
		if ((event.target as HTMLElement).getAttribute("role") != "gridcell") return;
		const next = neighbour(event.key);
		if (next == undefined) return;
		event.preventDefault();
		event.stopPropagation();
		if (next != focused) cellsOf(event.currentTarget)[next]?.focus();
	}

	function handleGridFocusin(event: FocusEvent) {
		const index = cellsOf(event.currentTarget).indexOf(event.target as HTMLElement);
		if (index != -1) focused = index;
	}
</script>

<span id="grid-description" class="sr-only">{$t("device_view.grid_description")}</span>
<div
	class="flex grow min-h-0 outline-none"
	class:overflow-auto={fit < MIN_ZOOM}
	class:hidden={$inspectedParentAction || selectedDevice != device.id}
	role="grid"
	aria-label={device.name}
	aria-describedby="grid-description"
	tabindex="-1"
	bind:clientWidth={availableWidth}
	bind:clientHeight={availableHeight}
	on:click={() => inspectedInstance.set(null)}
	on:keyup={() => inspectedInstance.set(null)}
	on:keydown|capture={handleGridKeydown}
	on:focusin={handleGridFocusin}
>
	<div class="deck-floor shrink-0 w-fit m-auto rounded-[2.25rem] bg-deck shadow-deck" style:padding="{DECK_PADDING}px" style:zoom role="presentation">
		<div class="flex flex-col" role="rowgroup">
			{#each keyRows as row, r}
				<div class="flex flex-row" role="row">
					{#each row as { context, place, label }, c}
						<Key
							{context}
							{place}
							{label}
							inslot={profile.keys[context.position]}
							on:clear={() => setSlot(context, null)}
							on:dragover={handleDragOver}
							on:drop={(event) => handleDrop(event, context)}
							on:dragstart={(event) => handleDragStart(event, context)}
							{handlePaste}
							size={keySize}
							tabindex={focused == r * device.columns + c ? 0 : -1}
						/>
					{/each}
				</div>
			{/each}
		</div>

		<div class="flex flex-row justify-between" role="row" style:width="{device.columns * KEY_SIZE}px">
			{#each encoders as { context, place }, i}
				<Key
					{context}
					{place}
					label={place}
					inslot={profile.sliders[context.position]}
					on:clear={() => setSlot(context, null)}
					on:dragover={handleDragOver}
					on:drop={(event) => handleDrop(event, context)}
					on:dragstart={(event) => handleDragStart(event, context)}
					{handlePaste}
					size={keySize}
					tabindex={focused == device.rows * device.columns + i ? 0 : -1}
				/>
			{/each}
		</div>

		<div class="flex flex-row items-center" class:pt-2={device.touchpoints > 0} role="row">
			{#each bottom as { context, place }, i}
				{@const isInfobar = context.controller == "Infobar"}
				<div class={isInfobar ? "px-3.5 py-[3.5px]" : ""}>
					<Key
						{context}
						{place}
						label={place}
						inslot={slotsOf(profile, context.controller)[context.position]}
						on:clear={() => setSlot(context, null)}
						on:dragover={handleDragOver}
						on:drop={(event) => handleDrop(event, context)}
						on:dragstart={(event) => handleDragStart(event, context)}
						{handlePaste}
						size={keySize}
						width={isInfobar ? 248 : keySize}
						height={isInfobar ? 58 : keySize}
						isTouchPoint={!isInfobar}
						tabindex={focused == device.rows * device.columns + device.encoders + i ? 0 : -1}
					/>
				</div>
			{/each}
		</div>
	</div>
</div>
