<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileSection } from "$lib/profileNames";

	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";

	import { t } from "$lib/i18n";
	import { openProfile } from "$lib/openProfiles";
	import { profileLists } from "$lib/profileLists";
	import { profileName } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { getImage } from "$lib/rendererHelper";
	import { view } from "$lib/view";

	import { tick } from "svelte";

	export let device: DeviceInfo;
	export let sections: ProfileSection[];

	type Result = { name: string; detail: string; profile: string; image: string | null; context: string | null };

	let show = false;
	let query = "";
	let selected = 0;
	let input: HTMLInputElement;
	let previousFocus: HTMLElement | null = null;

	const MAX_RESULTS = 8;

	$: nameOf = (id: string) => profileName(id, $profileLists[device.id]);
	// Plugins change keys all the time, so this is only kept up to date while it is needed.
	$: entries = show ? buildEntries(nameOf, sections, $profilePreviews[device.id] ?? {}) : [];
	function buildEntries(nameOf: (id: string) => string, sections: ProfileSection[], previews: (typeof $profilePreviews)[string]): Result[] {
		const ids = sections.flatMap(({ groups }) => groups.flatMap(({ pages }) => pages.map(({ id }) => id)));
		const profiles: Result[] = ids.map((id) => ({ name: nameOf(id), detail: $t("profile_manager.label"), profile: id, image: null, context: null }));
		const keys: Result[] = ids.flatMap((id) =>
			(previews[id]?.keys ?? []).flatMap((instance) => {
				if (!instance) return [];
				const state = instance.states[instance.current_state];
				const title = (state?.text_override || state?.text || "").replace(/\s+/g, " ").trim();
				return [
					{
						name: title || instance.action.name,
						detail: nameOf(id),
						profile: id,
						image: getImage(state?.image_override ?? state?.image, instance.action.icon),
						context: instance.context,
					},
				];
			}),
		);
		return [...profiles, ...keys];
	}

	$: terms = query.toLowerCase().trim().split(/\s+/);
	$: results = entries.filter(({ name, detail }) => terms.every((term) => `${name} ${detail}`.toLowerCase().includes(term))).slice(0, MAX_RESULTS);
	$: if (query != undefined) selected = 0;

	async function open() {
		if (show) return;
		previousFocus = document.activeElement as HTMLElement | null;
		query = "";
		show = true;
		await tick();
		input?.focus();
	}

	function close() {
		show = false;
		previousFocus?.focus();
	}

	async function go(result: Result | undefined) {
		if (!result) return;
		show = false;
		$inspectedParentAction = null;
		$view = "deck";
		await openProfile(device.id, result.profile);
		if (result.context) $inspectedInstance = result.context;
	}

	function handleKeydown(event: KeyboardEvent) {
		if (event.key == "ArrowDown") selected = Math.min(selected + 1, results.length - 1);
		else if (event.key == "ArrowUp") selected = Math.max(selected - 1, 0);
		else if (event.key == "Enter") go(results[selected]);
		else if (event.key == "Escape") close();
		else return;
		event.preventDefault();
		event.stopPropagation();
	}
</script>

<svelte:window
	on:keydown={(event) => {
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() == "k") {
			event.preventDefault();
			open();
		}
	}}
/>

<button
	class="flex flex-row grow items-center gap-3 min-w-0 h-12 px-4 text-left text-neutral-400 bg-neutral-900 hover:bg-neutral-700 transition-colors rounded-2xl"
	on:click={open}
>
	<MagnifyingGlass size="18" class="shrink-0" />
	<span class="grow truncate">{$t("jump_to.placeholder")}</span>
	<kbd class="shrink-0 px-2 py-0.5 font-sans text-sm bg-neutral-700 rounded-lg">Ctrl K</kbd>
</button>

{#if show}
	<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
	<div class="fixed inset-0 z-40 flex justify-center items-start px-4 pt-24 bg-black/70" on:click|self={close}>
		<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
		<div
			class="flex flex-col gap-1 w-full max-w-xl p-3 bg-neutral-900 rounded-3xl shadow-2xl"
			role="dialog"
			aria-label={$t("jump_to.placeholder")}
			on:keydown={handleKeydown}
		>
			<input
				bind:this={input}
				bind:value={query}
				class="w-full h-14 mb-1 px-5 text-lg text-neutral-200 bg-neutral-700 rounded-2xl"
				placeholder={$t("jump_to.placeholder")}
				aria-label={$t("jump_to.placeholder")}
				type="search"
				spellcheck="false"
			/>
			{#each results as result, i}
				<button
					class="flex flex-row items-center gap-3 px-3 py-2 text-left rounded-2xl"
					class:bg-neutral-700={i == selected}
					on:click={() => go(result)}
					on:mousemove={() => (selected = i)}
				>
					{#if result.image}
						<img src={result.image} alt="" class="shrink-0 w-10 h-10 object-cover bg-key rounded-xl" />
					{:else}
						<span class="flex shrink-0 justify-center items-center w-10 h-10 font-semibold text-neutral-200 bg-neutral-600 rounded-xl" aria-hidden="true">
							{result.name.charAt(0)}
						</span>
					{/if}
					<span class="grow truncate font-medium text-neutral-200">{result.name}</span>
					<span class="shrink-0 max-w-48 truncate text-sm text-neutral-400">{result.detail}</span>
				</button>
			{:else}
				<p class="px-3 py-4 text-neutral-400">{$t("jump_to.empty")}</p>
			{/each}
		</div>
	</div>
{/if}
