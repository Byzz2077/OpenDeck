<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { Plugin } from "$lib/Plugin";

	import CaretRight from "phosphor-svelte/lib/CaretRight";
	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";

	import { t } from "$lib/i18n";
	import { actionCategories } from "$lib/keyPanel";
	import { copiedItem } from "$lib/propertyInspector";
	import { getImage } from "$lib/rendererHelper";
	import { markReachable, moveFocus } from "$lib/rovingFocus";
	import { localisations } from "$lib/settings";
	import { PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { createEventDispatcher } from "svelte";

	const COLUMNS = 3;

	/** Whether an action can be added to what is selected. Others are dimmed, but can still be dragged elsewhere. */
	export let isSupported: (action: Action) => boolean = () => true;

	/** Fires "add" when an action is chosen by clicking it instead of dragging it. */
	const dispatch = createEventDispatcher<{ add: Action }>();

	type Category = { icon?: string; actions: Action[] };
	let categories: { [name: string]: Category } = {};
	let plugins: Plugin[] = [];
	export async function reload() {
		categories = await invoke("get_categories");
		$actionCategories = Object.fromEntries(Object.entries(categories).flatMap(([name, { actions }]) => actions.map(({ uuid }) => [uuid, name])));
		plugins = await invoke("list_plugins");
	}
	reload();

	let query: string = "";
	$: search = query.toLowerCase().trim();
	$: nameOf = ({ plugin, uuid, name }: Action): string => $localisations?.[plugin]?.[uuid]?.Name ?? name;
	$: matches = (action: Action) => [action.name, nameOf(action)].some((name) => name.toLowerCase().includes(search));
	$: shownCategories = Object.entries(categories)
		.sort(([a], [b]) => Number(b == PRODUCT_NAME) - Number(a == PRODUCT_NAME) || a.localeCompare(b))
		.map(([name, category]) => ({
			name,
			icon: iconOf(category, plugins),
			actions: name.toLowerCase().includes(search) ? category.actions : category.actions.filter(matches),
		}))
		.filter(({ actions }) => actions.length > 0);

	/** Categories without an icon have the one of their plugin, if all of their actions are from the same one. */
	function iconOf({ icon, actions }: Category, plugins: Plugin[]): string | undefined {
		if (icon) return icon;
		const plugin = actions[0]?.plugin;
		return actions.every((action) => action.plugin == plugin) ? plugins.find(({ id }) => id == plugin)?.icon : undefined;
	}

	function handleListFocusin({ currentTarget, target }: FocusEvent) {
		const items = [...(currentTarget as HTMLElement).querySelectorAll<HTMLElement>("[role='option']")];
		const index = items.indexOf(target as HTMLElement);
		if (index != -1) markReachable(items, index);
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
		{#each shownCategories as { name, icon, actions } (name)}
			<details open={name == PRODUCT_NAME || query.trim() != ""}>
				<summary
					class="flex flex-row items-center gap-2 px-3 py-2.5 font-medium text-neutral-200 hover:bg-neutral-700 transition-colors rounded-xl cursor-pointer"
				>
					{#if icon}
						<img src={getImage(icon, undefined)} alt="" class="w-5 h-5 rounded-xs" />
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
					on:keydown={(event) => moveFocus(event, "[role='option']", COLUMNS)}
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
							aria-label={nameOf(action)}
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
							<img src={getImage(action.icon, undefined)} alt="" class="w-12 h-12 object-cover bg-key rounded-xl pointer-events-none" />
							<span class="w-full text-xs leading-tight font-medium text-neutral-200 line-clamp-2 wrap-anywhere">{nameOf(action)}</span>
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
