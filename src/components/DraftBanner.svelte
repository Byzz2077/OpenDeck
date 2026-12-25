<script lang="ts">
	import type { Draft } from "$lib/assistant";

	import Sparkle from "phosphor-svelte/lib/Sparkle";

	import { t } from "$lib/i18n";
	import { profileManager } from "$lib/singletons";
	import { selectedDraft, view } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";

	/** The draft that is open on the deck. */
	export let draft: Draft;
	export let target: string;

	async function done() {
		const existing: string[] = await invoke("get_profiles", { device: draft.device });
		await $profileManager?.openProfile(existing.includes(target) ? target : (existing.find((id) => id == "Default") ?? existing[0]));
		$selectedDraft = draft.id;
		$view = "assistant";
	}
</script>

<div class="flex flex-row shrink-0 items-center gap-3 mb-3 py-2 pl-4 pr-2 text-neutral-200 bg-neutral-900 rounded-2xl" role="status">
	<Sparkle size="22" weight="fill" class="shrink-0 text-(--accent)" />
	<p class="grow min-w-0 leading-snug">
		<span class="font-semibold">{draft.title}</span>
		<span class="text-neutral-400">{$t("assistant.trying")}</span>
	</p>
	<button class="popup-button shrink-0 bg-(--accent)! text-neutral-800!" on:click={done}>{$t("assistant.trying.done")}</button>
</div>
