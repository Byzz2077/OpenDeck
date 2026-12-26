<script lang="ts">
	import Popup from "./Popup.svelte";
	import Switch from "./Switch.svelte";

	import { assistant, type AssistantSetup, type Draft, isOpen } from "$lib/assistant";
	import { t } from "$lib/i18n";
	import { settings } from "$lib/settings";
	import { selectedDraft } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";
	import { message } from "@tauri-apps/plugin-dialog";

	export let selected: Draft | undefined;

	let setup: AssistantSetup | undefined;
	invoke<AssistantSetup>("get_assistant_setup").then((value) => (setup = value));

	let restart = false;
	async function connectClaude() {
		if (!setup) return;
		const connect = !setup.claude_connected;
		try {
			setup = await invoke("connect_claude", { connect });
			restart = true;
		} catch (error: any) {
			message(String(error), { title: $t("assistant.failed"), buttons: { ok: $t("dialog.ok") } });
		}
	}

	let showSetup = false;
	let copied = false;
	$: configuration = setup ? JSON.stringify({ mcpServers: { OpenDeck: { command: setup.command, args: setup.args } } }, null, 2) : "";
	async function copy() {
		await navigator.clipboard.writeText(configuration);
		copied = true;
		setTimeout(() => (copied = false), 2000);
	}

	$: waiting = $assistant.drafts.filter(isOpen);
	$: closed = $assistant.drafts.filter((draft) => !isOpen(draft));
	const time = (seconds: number) => new Date(seconds * 1000).toLocaleString([], { dateStyle: "short", timeStyle: "short" });
</script>

<aside class="flex flex-col shrink-0 gap-6 w-[21rem] p-5 text-neutral-200 bg-neutral-900 rounded-3xl shadow-2xl overflow-y-auto">
	{#if $assistant.drafts.length > 0}
		<div class="flex flex-col gap-1">
			<h2 class="mb-1.5 font-bold text-lg">{$t("assistant.drafts")}</h2>
			{#each [...waiting, ...closed].slice(0, 8) as draft (draft.id)}
				<button
					class="px-3.5 py-2.5 text-left rounded-2xl transition-colors {draft.id == selected?.id ? 'bg-neutral-700' : 'hover:bg-neutral-800'}"
					class:opacity-60={!isOpen(draft) && draft.id != selected?.id}
					on:click={() => ($selectedDraft = draft.id)}
					aria-pressed={draft.id == selected?.id}
				>
					<span class="block font-medium truncate">{draft.title}</span>
					<span class="block text-sm text-neutral-400">{$t(`assistant.state.${draft.status}`)}, {time(draft.updated)}</span>
				</button>
			{/each}
		</div>
	{/if}

	<div class="flex flex-col gap-2.5">
		<h2 class="font-bold text-lg">{$t("assistant.apps")}</h2>
		<div class="flex flex-row items-center gap-3">
			<span class="grow min-w-0">
				<span class="block font-medium">Claude Desktop</span>
				<span class="block text-sm leading-snug text-neutral-400">
					{!setup?.claude_installed
						? $t("assistant.claude.missing")
						: restart
							? $t("assistant.claude.restart")
							: setup.claude_connected
								? $t("assistant.claude.connected")
								: ""}
				</span>
			</span>
			{#if setup?.claude_installed}
				<button class="popup-button shrink-0 {setup.claude_connected ? '' : 'bg-(--accent)! text-neutral-800!'}" on:click={connectClaude}>
					{setup.claude_connected ? $t("assistant.disconnect") : $t("assistant.connect")}
				</button>
			{/if}
		</div>
		<div class="flex flex-row items-center gap-3">
			<span class="grow min-w-0">
				<span class="block font-medium">{$t("assistant.other")}</span>
				<span class="block text-sm leading-snug text-neutral-400">{$t("assistant.other.hint")}</span>
			</span>
			<button class="popup-button shrink-0" on:click={() => (showSetup = true)}>{$t("assistant.other.show")}</button>
		</div>
		{#if $assistant.last_used}
			<p class="text-sm text-neutral-400">{$t("assistant.last_used", { client: $assistant.last_used[0], time: time($assistant.last_used[1]) })}</p>
		{/if}
	</div>

	{#if $settings}
		<div class="flex flex-col">
			<h2 class="font-bold text-lg">{$t("assistant.permissions")}</h2>
			<Switch label={$t("assistant.small_changes")} description={$t("assistant.small_changes.hint")} bind:checked={$settings.assistant_small_changes} />
			<Switch label={$t("assistant.press_keys")} description={$t("assistant.press_keys.hint")} bind:checked={$settings.assistant_press_keys} />
			<Switch label={$t("assistant.on")} description={$t("assistant.on.hint")} bind:checked={$settings.assistant} />
		</div>
	{/if}
</aside>

<Popup show={showSetup} title={$t("assistant.other")} width="38rem" on:close={() => (showSetup = false)}>
	<div class="flex flex-col gap-3 pt-1 text-neutral-200">
		<p class="text-neutral-300">{$t("assistant.other.text")}</p>
		<pre class="p-4 text-sm whitespace-pre-wrap wrap-anywhere bg-key rounded-2xl select-text">{configuration}</pre>
		<button class="popup-button self-end" on:click={copy}>{copied ? $t("assistant.copied") : $t("assistant.copy")}</button>
	</div>
</Popup>
