<script lang="ts">
	import type { Action } from "$lib/Action";

	import CaretRight from "phosphor-svelte/lib/CaretRight";
	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";

	import { t } from "$lib/i18n";
	import { actionCategories } from "$lib/keyPanel";
	import { getWebserverUrl } from "$lib/ports";
	import { copiedItem } from "$lib/propertyInspector";
	import { localisations } from "$lib/settings";
	import { PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { createEventDispatcher } from "svelte";

	const COLUMNS = 3;

	/** Whether an action can be added to what is selected. Others are dimmed, but can still be dragged elsewhere. */
	export let isSupported: (action: Action) => boolean = () => true;

	/** Fires "add" when an action is chosen by clicking it instead of dragging it. */
	const dispatch = createEventDispatcher<{ add: Action }>();

	let categories: { [name: string]: { icon?: string; actions: Action[] } } = {};
	let plugins: any[] = [];
	export async function reload() {
		categories = await invoke("get_categories");
		$actionCategories = Object.fromEntries(Object.entries(categories).flatMap(([name, { actions }]) => actions.map(({ uuid }) => [uuid, name])));
		plugins = await invoke("list_plugins");
	}
	reload();

	let query: string = "";
	let filteredCategories: [string, { icon?: string; actions: Action[] }][] = [];
	$: {
		let lowerCaseQuery = query.toLowerCase().trim();
		filteredCategories = Object.entries(categories)
			.sort((a, b) => (a[0] == PRODUCT_NAME ? -1 : b[0] == PRODUCT_NAME ? 1 : a[0].localeCompare(b[0])))
			.map(([categoryName, { icon, actions }]): [string, { icon?: string; actions: Action[] }] => {
				if (!categoryName.toLowerCase().includes(lowerCaseQuery)) {
					actions = actions.filter((action) => action.name.toLowerCase().includes(lowerCaseQuery));
				}
				return [categoryName, { icon, actions }];
			})
			.filter(([_, { actions }]) => actions.length > 0);
	}

	function handleListKeydown(event: KeyboardEvent) {
		if (!["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
		const list = event.currentTarget as HTMLElement;
		const items = Array.from(list.querySelectorAll("[role='option']"));
		const currentIndex = items.indexOf(event.target as Element);
		if (currentIndex == -1) return;

		event.preventDefault();

		let newIndex = currentIndex;
		switch (event.key) {
			case "ArrowRight":
				newIndex = Math.min(currentIndex + 1, items.length - 1);
				break;
			case "ArrowLeft":
				newIndex = Math.max(currentIndex - 1, 0);
				break;
			case "ArrowDown":
				newIndex = Math.min(currentIndex + COLUMNS, items.length - 1);
				break;
			case "ArrowUp":
				newIndex = Math.max(currentIndex - COLUMNS, 0);
				break;
			case "Home":
				newIndex = 0;
				break;
			case "End":
				newIndex = items.length - 1;
				break;
		}

		if (newIndex == currentIndex) return;
		(items[currentIndex] as HTMLElement).tabIndex = -1;
		(items[newIndex] as HTMLElement).tabIndex = 0;
		(items[newIndex] as HTMLElement).focus();
	}

	function handleListFocusin(event: FocusEvent) {
		const list = event.currentTarget as HTMLElement;
		const items = Array.from(list.querySelectorAll("[role='option']"));
		const index = items.indexOf(event.target as Element);
		if (index == -1) return;
		for (let i = 0; i < items.length; i++) {
			(items[i] as HTMLElement).tabIndex = i == index ? 0 : -1;
		}
	}
</script>

<div class="flex flex-col grow min-h-0">
	<div class="flex flex-row items-center mb-3 bg-neutral-700 rounded-xl focus-within:outline-solid focus-within:outline-2 focus-within:outline-blue-500">
		<MagnifyingGlass size="13" class="ml-3 mr-1 text-neutral-400" />
		<input
			bind:value={query}
			class="w-full py-2.5 pr-2 text-sm text-neutral-300"
			placeholder={$t("action_list.search_placeholder")}
			type="search"
			spellcheck="false"
		/>
	</div>

	<span id="action-list-hint" class="sr-only">{$t("action_list.hint")}</span>
	<div class="grow min-h-0 panel-scroll select-none">
		{#each filteredCategories as [name, { icon, actions }] (name)}
			<details open={name == PRODUCT_NAME || query.trim() != ""}>
				<summary
					class="flex flex-row items-center gap-2 px-3 py-2.5 font-medium text-neutral-200 hover:bg-neutral-700 transition-colors rounded-xl cursor-pointer"
				>
					{#if icon || (actions[0] && plugins.find((x) => x.id == actions[0].plugin) && categories[name].actions.every((x) => x.plugin == actions[0].plugin))}
						<img
							src={icon
								? !icon.startsWith("opendeck/")
									? getWebserverUrl(icon)
									: icon.replace("opendeck", "")
								: getWebserverUrl(plugins.find((x) => x.id == actions[0].plugin).icon)}
							alt={name}
							class="w-5 h-5 rounded-xs"
						/>
					{/if}
					<span class="grow truncate">{name}</span>
					<span class="text-sm text-neutral-400">{actions.length}</span>
					<CaretRight size="14" class="caret text-neutral-400 transition-transform" />
				</summary>
				<div
					class="grid grid-cols-3 gap-2 pt-1 pb-3"
					role="listbox"
					aria-label={name}
					aria-describedby="action-list-hint"
					tabindex="-1"
					on:keydown={handleListKeydown}
					on:focusin={handleListFocusin}
				>
					{#each actions as action, i}
						<div
							class="flex flex-col items-center gap-2 min-w-0 px-1.5 py-3 text-center bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-2xl cursor-grab active:cursor-grabbing"
							class:opacity-40={!isSupported(action)}
							draggable="true"
							title={$localisations?.[action.plugin]?.[action.uuid]?.Tooltip ?? action.tooltip}
							role="option"
							aria-selected="false"
							tabindex={i == 0 ? 0 : -1}
							aria-label={$localisations?.[action.plugin]?.[action.uuid]?.Name ?? action.name}
							on:dragstart={(event) => {
								if (!event.dataTransfer) return;
								event.dataTransfer.effectAllowed = "copy";
								event.dataTransfer.setData("action", JSON.stringify(action));
							}}
							on:click={() => dispatch("add", action)}
							on:keydown={(event) => {
								if (event.key == "Enter") dispatch("add", action);
								if ((event.ctrlKey || event.metaKey) && event.key == "c") {
									copiedItem.set({ type: "action", action });
								}
							}}
						>
							<img
								src={!action.icon.startsWith("opendeck/") ? getWebserverUrl(action.icon) : action.icon.replace("opendeck", "")}
								alt=""
								class="w-12 h-12 object-cover bg-key rounded-xl pointer-events-none"
							/>
							<span class="w-full text-xs leading-tight font-medium text-neutral-200 line-clamp-2 wrap-anywhere"
								>{$localisations?.[action.plugin]?.[action.uuid]?.Name ?? action.name}</span
							>
						</div>
					{/each}
				</div>
			</details>
		{/each}
	</div>
</div>

<style>
	details[open] :global(.caret) {
		transform: rotate(90deg);
	}
</style>
