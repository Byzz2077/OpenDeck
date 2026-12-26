<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Key from "./Key.svelte";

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

	function handleDragStart({ dataTransfer }: DragEvent, controller: string, position: number) {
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

	async function handleDrop({ dataTransfer }: DragEvent, controller: string, position: number) {
		let context = { device: device.id, profile: profile.id, controller, position };
		let array = controller == "Encoder" ? profile.sliders : controller == "Infobar" ? profile.infobars : profile.keys;
		if (dataTransfer?.getData("action")) {
			let action = JSON.parse(dataTransfer?.getData("action"));
			if (array[position]) {
				return;
			}
			const create: InstanceRequest = () => invoke("create_instance", { context, action });
			array[position] = await withLatestState(context, create);
			profile = profile;
		} else if (dataTransfer?.getData("controller")) {
			let oldController = dataTransfer?.getData("controller");
			let oldArray = oldController == "Encoder" ? profile.sliders : oldController == "Infobar" ? profile.infobars : profile.keys;
			let oldPosition = parseInt(dataTransfer?.getData("position"));
			const source = { device: device.id, profile: profile.id, controller: oldController, position: oldPosition };
			const move: InstanceRequest = () => invoke("move_instance", { source, destination: context, retain: false });
			let response = await withLatestState(context, move);
			if (response) {
				array[position] = response;
				oldArray[oldPosition] = null;
				profile = profile;
			}
		}
	}

	/** Adds an action to a slot, in place of the one it has, and selects it. */
	export async function addAction(action: Action, destination: Context) {
		if (!action.controllers.includes(destination.controller)) return;
		const slots = slotsOf(profile, destination.controller);
		const replace = slots[destination.position] != null;
		if (replace) {
			// The property inspector of the previous action has to go first, as the new instance has the same context.
			slots[destination.position] = null;
			profile = profile;
			$inspectedInstance = destination;
			await tick();
		}
		const create: InstanceRequest = () => invoke(replace ? "replace_instance" : "create_instance", { context: destination, action });
		const created = await withLatestState(destination, create, replace);
		slots[destination.position] = created;
		profile = profile;
		if (created) $inspectedInstance = created.context;
	}

	async function handlePaste(item: CopiedItem, destination: Context) {
		let array = destination.controller == "Encoder" ? profile.sliders : destination.controller == "Infobar" ? profile.infobars : profile.keys;

		if (item.type == "action") {
			if (array[destination.position]) return;
			const create: InstanceRequest = () => invoke("create_instance", { context: destination, action: item.action });
			array[destination.position] = await withLatestState(destination, create);
			profile = profile;
			return;
		}

		const move: InstanceRequest = () => invoke("move_instance", { source: item.source, destination, retain: true });
		let response = await withLatestState(destination, move);
		if (response) {
			array[destination.position] = response;
			profile = profile;
		}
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

	// Grid navigation: track focused cell and compute row lengths for arrow key movement.
	let focusedRow = 0;
	let focusedCol = 0;

	$: gridRowLengths = [
		...Array(device.rows).fill(device.columns),
		...(device.encoders > 0 ? [device.encoders] : []),
		...(device.touchpoints > 0 || device.infobars > 0 ? [device.touchpoints + device.infobars] : []),
	];
	$: encoderRowIndex = device.rows;
	$: touchpointRowIndex = device.rows + (device.encoders > 0 ? 1 : 0);
	$: keypadRowWidth = device.columns * KEY_SIZE;

	function flatIndexFromRowCol(row: number, col: number): number {
		let index = 0;
		for (let r = 0; r < row; r++) index += gridRowLengths[r];
		return index + col;
	}

	function rowColFromFlatIndex(flatIndex: number): [number, number] {
		let remaining = flatIndex;
		for (let r = 0; r < gridRowLengths.length; r++) {
			if (remaining < gridRowLengths[r]) return [r, remaining];
			remaining -= gridRowLengths[r];
		}
		return [0, 0];
	}

	function handleGridKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement;
		if (target.getAttribute("role") !== "gridcell") return;
		if (!["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;

		event.preventDefault();
		event.stopPropagation();

		let newRow = focusedRow;
		let newCol = focusedCol;

		switch (event.key) {
			case "ArrowRight":
				newCol = Math.min(focusedCol + 1, gridRowLengths[focusedRow] - 1);
				break;
			case "ArrowLeft":
				newCol = Math.max(focusedCol - 1, 0);
				break;
			case "ArrowDown":
				newRow = Math.min(focusedRow + 1, gridRowLengths.length - 1);
				newCol = Math.min(focusedCol, gridRowLengths[newRow] - 1);
				break;
			case "ArrowUp":
				newRow = Math.max(focusedRow - 1, 0);
				newCol = Math.min(focusedCol, gridRowLengths[newRow] - 1);
				break;
			case "Home":
				newCol = 0;
				break;
			case "End":
				newCol = gridRowLengths[focusedRow] - 1;
				break;
		}

		if (newRow === focusedRow && newCol === focusedCol) return;

		focusedRow = newRow;
		focusedCol = newCol;

		const grid = event.currentTarget as HTMLElement;
		const cells = grid.querySelectorAll("[role='gridcell']");
		(cells[flatIndexFromRowCol(newRow, newCol)] as HTMLElement)?.focus();
	}

	function handleGridFocusin(event: FocusEvent) {
		const grid = event.currentTarget as HTMLElement;
		const cells = Array.from(grid.querySelectorAll("[role='gridcell']"));
		const index = cells.indexOf(event.target as Element);
		if (index === -1) return;
		[focusedRow, focusedCol] = rowColFromFlatIndex(index);
	}
</script>

{#key device}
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
				{#each { length: device.rows } as _, r}
					<div class="flex flex-row" role="row">
						{#each { length: device.columns } as _, c}
							<Key
								context={{ device: device.id, profile: profile.id, controller: "Keypad", position: r * device.columns + c }}
								place={describeSlot({ device: device.id, profile: profile.id, controller: "Keypad", position: r * device.columns + c }, device, $t)}
								bind:inslot={profile.keys[r * device.columns + c]}
								on:dragover={handleDragOver}
								on:drop={(event) => handleDrop(event, "Keypad", r * device.columns + c)}
								on:dragstart={(event) => handleDragStart(event, "Keypad", r * device.columns + c)}
								{handlePaste}
								size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
								label="{$t('device_view.key')} {String.fromCharCode(65 + r)}{c + 1}"
								tabindex={focusedRow === r && focusedCol === c ? 0 : -1}
							/>
						{/each}
					</div>
				{/each}
			</div>

			<div class="flex flex-row justify-between" role="row" style={`width: ${keypadRowWidth}px;`}>
				{#each { length: device.encoders } as _, i}
					<Key
						context={{ device: device.id, profile: profile.id, controller: "Encoder", position: i }}
						place={describeSlot({ device: device.id, profile: profile.id, controller: "Encoder", position: i }, device, $t)}
						bind:inslot={profile.sliders[i]}
						on:dragover={handleDragOver}
						on:drop={(event) => handleDrop(event, "Encoder", i)}
						on:dragstart={(event) => handleDragStart(event, "Encoder", i)}
						{handlePaste}
						size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
						label="{$t('device_view.encoder')} {i + 1}"
						tabindex={focusedRow === encoderRowIndex && focusedCol === i ? 0 : -1}
					/>
				{/each}
			</div>

			<div class="flex flex-row items-center" class:pt-2={device.touchpoints > 0} role="row">
				{#each { length: device.touchpoints } as _, i}
					<!-- On the Stream Deck Neo, the infobar display sits physically between the two touchpoints. -->
					{#if device.infobars > 0 && i === 1}
						{#each { length: device.infobars } as _, j}
							<div class="px-3.5 py-[3.5px]">
								<Key
									context={{ device: device.id, profile: profile.id, controller: "Infobar", position: j }}
									place={describeSlot({ device: device.id, profile: profile.id, controller: "Infobar", position: j }, device, $t)}
									bind:inslot={profile.infobars[j]}
									on:dragover={handleDragOver}
									on:drop={(event) => handleDrop(event, "Infobar", j)}
									on:dragstart={(event) => handleDragStart(event, "Infobar", j)}
									{handlePaste}
									size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
									width={248}
									height={58}
								/>
							</div>
						{/each}
					{/if}
					<Key
						context={{ device: device.id, profile: profile.id, controller: "Keypad", position: device.rows * device.columns + i }}
						place={describeSlot({ device: device.id, profile: profile.id, controller: "Keypad", position: device.rows * device.columns + i }, device, $t)}
						bind:inslot={profile.keys[device.rows * device.columns + i]}
						on:dragover={handleDragOver}
						on:drop={(event) => handleDrop(event, "Keypad", device.rows * device.columns + i)}
						on:dragstart={(event) => handleDragStart(event, "Keypad", device.rows * device.columns + i)}
						{handlePaste}
						size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
						isTouchPoint
						label="{$t('device_view.touchpoint')} {i + 1}"
						tabindex={focusedRow === touchpointRowIndex && focusedCol === i ? 0 : -1}
					/>
				{/each}
			</div>
		</div>
	</div>
{/key}
