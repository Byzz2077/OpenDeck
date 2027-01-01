<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Profile } from "$lib/Profile";

	import Trash from "phosphor-svelte/lib/Trash";
	import Key from "./Key.svelte";

	import { t } from "$lib/i18n";
	import { copiedItem, inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { focusItem, moveFocus } from "$lib/rovingFocus";

	import { invoke } from "@tauri-apps/api/core";
	import { onMount, tick } from "svelte";

	export let profile: Profile;

	/** Goes back to the deck, with the key itself selected instead of one of its steps. */
	function close() {
		$inspectedInstance = $inspectedParentAction;
		$inspectedParentAction = null;
	}

	const ITEM = "[role='listitem']";
	let listEl: HTMLDivElement;
	onMount(() => listEl.querySelector<HTMLElement>(ITEM)?.focus());

	// Kept while this view closes, as the store is cleared before it is gone.
	let parent = $inspectedParentAction!;
	$: if ($inspectedParentAction) parent = $inspectedParentAction;
	$: parentInstance = profile.keys[parent.position];
	$: children = parentInstance?.children ?? [];
	$: parentUuid = parentInstance?.action.uuid;
	$: title = $t(parentUuid == "opendeck.toggleaction" ? "parent_action_view.toggle" : "parent_action_view.multi");
	$: parentContext = parentInstance?.context;
	$: parentSettings = parentInstance?.settings;

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (event.dataTransfer?.types.includes("action")) event.dataTransfer.dropEffect = "copy";
	}

	export async function addAction(action: Action) {
		if (
			(parentUuid == "opendeck.multiaction" && !action.supported_in_multi_actions) ||
			(parentUuid == "opendeck.toggleaction" && (action.uuid == "opendeck.multiaction" || action.uuid == "opendeck.toggleaction"))
		) {
			return;
		}
		let response: ActionInstance | null = await invoke("create_instance", { context: parent, action });
		if (response) profile.keys[parent.position] = response;
	}

	async function handleDrop({ dataTransfer }: DragEvent) {
		if (dataTransfer?.getData("action")) {
			let action = JSON.parse(dataTransfer?.getData("action"));
			await addAction(action);
		}
	}

	async function handlePaste() {
		if (!$copiedItem || $copiedItem.type != "action") return;
		await addAction($copiedItem.action);
	}

	async function removeInstance(index: number, refocus = false) {
		await invoke("remove_instance", { context: children[index].context });
		children.splice(index, 1);
		profile.keys[parent.position]!.children = children;
		// The delay before a step goes with it, or the one after it if it is the first.
		profile.keys[parent.position]!.settings.delays?.splice(Math.max(index - 1, 0), 1);

		if (!refocus) return;

		await tick();
		focusItem([...listEl.querySelectorAll<HTMLElement>(ITEM)], Math.max(0, Math.min(index, children.length - 1)));
	}

	async function setDelay(index: number, event: Event) {
		const target = event.currentTarget as HTMLInputElement;
		const val = Math.max(0, parseInt(target.value) || 0);
		const settings = await invoke<any>("set_child_delay", { parentContext, index, delayMs: val });
		profile.keys[parent.position]!.settings = settings;
	}
</script>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape" && !event.defaultPrevented) close();
	}}
/>

<div class="px-6 pt-6 pb-4 text-neutral-300">
	<button class="float-right text-xl" on:click={close} aria-label={$t("settings.close")}>✕</button>
	<h1 class="font-semibold text-2xl">{title}</h1>
</div>

<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
<div
	bind:this={listEl}
	class="flex flex-col grow min-h-0 overflow-auto"
	on:click={() => ($inspectedInstance = $inspectedParentAction)}
	role="list"
	aria-label="{title} {$t('parent_action_view.children')}"
	on:keydown={(event) => moveFocus(event, ITEM)}
>
	{#each children as instance, index}
		<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
		<div
			class="flex flex-row items-center mx-4 my-1 bg-black/35 hover:bg-black/50 transition-colors rounded-2xl focus-within:outline-solid focus-within:outline-offset-2 focus-within:outline-blue-500"
			class:my-2={parentUuid == "opendeck.toggleaction"}
			on:click|stopPropagation={() => ($inspectedInstance = instance.context)}
			on:focus|stopPropagation={() => ($inspectedInstance = instance.context)}
			on:keydown={(e) => {
				if (e.key == "Delete") removeInstance(index, true);
			}}
			role="listitem"
			tabindex={index == 0 ? 0 : -1}
		>
			<Key
				inslot={instance}
				context={null}
				active={false}
				scale={3 / 4}
				role="presentation"
				tabindex={-1}
				label="{title} {$t('parent_action_view.child')} {index + 1}"
			/>
			<p class="ml-4 text-xl text-neutral-300">{instance.action.name}</p>
			<button
				class="ml-auto mr-10"
				on:click|stopPropagation={() => removeInstance(index)}
				tabindex={-1}
				aria-label={$t("parent_action_view.remove", { name: instance.action.name })}
			>
				<Trash size="32" class="text-neutral-400" />
			</button>
		</div>

		{#if parentUuid == "opendeck.multiaction" && index < children.length - 1}
			<div class="flex flex-row items-center gap-2 mx-14 my-1 px-3 py-2 bg-neutral-800 border border-dashed border-neutral-600 rounded-lg">
				<span class="text-xs text-neutral-400">{$t("parent_action_view.delay.label")}</span>
				<input
					type="number"
					min="0"
					max="300000"
					step="100"
					value={parentSettings?.delays?.[index] ?? 100}
					on:input={(e) => setDelay(index, e)}
					class="no-spinner w-20 px-1 py-0.5 text-center text-sm text-neutral-300 bg-neutral-900 border border-neutral-600 rounded"
					aria-label={$t("parent_action_view.delay.aria", { name: children[index + 1].action.name })}
				/>
				<span class="text-xs text-neutral-500">ms</span>
			</div>
		{/if}
	{/each}
	<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
	<div
		class="flex flex-row items-center mx-4 mt-2 mb-4 p-3 bg-black/35 hover:bg-black/50 transition-colors border border-dashed border-neutral-600 rounded-lg focus-within:outline-solid focus-within:outline-offset-2 focus-within:outline-blue-500"
		on:dragover={handleDragOver}
		on:drop={handleDrop}
		on:click={() => ($inspectedInstance = $inspectedParentAction)}
		on:focus={() => ($inspectedInstance = $inspectedParentAction)}
		on:keydown={(e) => {
			if ((e.ctrlKey || e.metaKey) && e.key == "v") handlePaste();
		}}
		role="listitem"
		tabindex={children.length == 0 ? 0 : -1}
		aria-label={$t("parent_action_view.drag_copy")}
	>
		<img src="/cube.png" class="m-2 w-24 rounded-xl" alt="" />
		<p class="ml-4 text-xl text-neutral-400">{$t("parent_action_view.drag_paste")}</p>
	</div>
</div>

<style>
	:global(.no-spinner::-webkit-outer-spin-button),
	:global(.no-spinner::-webkit-inner-spin-button) {
		-webkit-appearance: none;
		margin: 0;
	}
	:global(.no-spinner[type="number"]) {
		-moz-appearance: textfield;
		appearance: textfield;
	}
</style>
