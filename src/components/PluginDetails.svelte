<script lang="ts">
	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";
	import DownloadSimple from "phosphor-svelte/lib/DownloadSimple";
	import Robot from "phosphor-svelte/lib/Robot";
	import Popup from "./Popup.svelte";

	import type { Plugin } from "$lib/Plugin";
	import { fetchReleases, repositoryName } from "$lib/github";
	import { t } from "$lib/i18n";
	import type { GitHubPlugin } from "$lib/pluginUpdates";
	import { loadReadme, renderMarkdown } from "$lib/readme";
	import { settings } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { onMount } from "svelte";

	export let name: string;
	export let author: string = "";
	export let icon: string;
	/** Where the plugin comes from, if it is in the open-source plugin list or its manifest has a link to GitHub. */
	export let details: GitHubPlugin | undefined = undefined;
	export let installed: Plugin | undefined = undefined;
	export let version: string = installed?.version ?? "";
	export let update: string | false | undefined = undefined;

	export let install: (() => void) | undefined = undefined;
	export let remove: () => void;
	export let close: () => void;

	const repository = details && repositoryName(details.repository);
	const owner = repository?.split("/")[0];
	const openUrl = (url: string) => invoke("open_url", { url });

	/** HTML of the README, or undefined while it is loading. */
	let readme: string | undefined;
	let downloadCount = 0;

	function handleReadmeClick(event: MouseEvent) {
		const link = (event.target as HTMLElement).closest("a");
		if (!link) return;
		event.preventDefault();
		if (/^https?:/.test(link.href)) openUrl(link.href);
	}

	async function showReadme(repository: string) {
		const content = await loadReadme(repository).catch((error) => console.error("Failed to load README", error));
		readme = content ?? (await renderMarkdown($t("plugin_details.readme.not_found", { repo: repository })));
	}

	async function countDownloads(repository: string) {
		try {
			const releases = await fetchReleases(repository);
			downloadCount = releases.flatMap(({ assets }) => assets).reduce((total, asset) => total + asset.download_count, 0);
		} catch (error) {
			console.error("Failed to count downloads", error);
		}
	}

	onMount(() => {
		if (!details || !repository) return;
		showReadme(repository);
		countDownloads(details.repository);
	});
</script>

<Popup show label={$t("plugin_details.title", { name })} on:close={close}>
	<div slot="header" class="flex flex-row items-center gap-4">
		<img src={icon} alt="" class="shrink-0 w-20 h-20 object-cover bg-key rounded-3xl" />
		<div class="min-w-0">
			<h2 class="font-bold text-2xl leading-tight">{name}</h2>
			<div class="flex flex-row flex-wrap items-center gap-x-3 gap-y-1 mt-1 text-neutral-400">
				{#if owner}
					<button class="flex flex-row items-center gap-1.5 hover:underline" on:click={() => openUrl("https://github.com/" + owner)}>
						<img src={"https://avatars.githubusercontent.com/" + owner} alt="" class="w-5 h-5 rounded-full" />
						{author}
					</button>
				{:else if author}
					<span>{author}</span>
				{/if}
				{#if details?.flags?.ai_assisted}
					<Robot size="18" class="text-yellow-500" />
				{/if}
				{#if installed}
					<span class="whitespace-nowrap">{$t("plugin_details.version", { version })}</span>
				{/if}
				{#if downloadCount}
					<span class="flex flex-row items-center gap-1">{downloadCount} <DownloadSimple size={16} /></span>
				{/if}
			</div>
		</div>
	</div>

	<div class="flex flex-row flex-wrap gap-2 mb-5">
		{#if install && (!installed || update)}
			<button class="popup-button bg-(--accent)! text-neutral-800!" on:click={install}>
				{update ? $t("plugin_details.update", { version: update }) : $t("plugin_details.install")}
			</button>
		{/if}
		{#if installed?.has_settings_interface && installed.registered}
			<button class="popup-button" on:click={() => invoke("show_settings_interface", { plugin: installed?.id })}>{$t("plugin_manager.plugin_settings")}</button>
		{/if}
		{#if installed && !installed.registered}
			<button class="popup-button" on:click={() => invoke("open_log_directory")}>{$t("plugin_manager.view_logs")}</button>
		{/if}
		{#if installed && $settings?.developer}
			<button class="popup-button" on:click={() => invoke("reload_plugin", { id: installed?.id })}>{$t("plugin_manager.reload")}</button>
		{/if}
		{#if details}
			<button class="popup-button" on:click={() => openUrl(details?.download_url ?? details?.repository + "/releases/latest")}>
				<ArrowSquareOut size={18} />
				GitHub
			</button>
		{/if}
		{#if installed && !installed.builtin}
			<button class="popup-button text-red-400!" on:click={remove}>{$t("plugin_manager.remove")}</button>
		{/if}
	</div>

	{#if details}
		<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-noninteractive-element-interactions -->
		<div class="p-5 plugin-readme text-neutral-300 bg-neutral-800 rounded-2xl wrap-anywhere" on:click={handleReadmeClick} role="region">
			{#if readme == undefined}
				<strong>{$t("plugin_details.loading")}</strong>
			{:else}
				{@html readme}
			{/if}
		</div>
	{:else}
		<p class="text-neutral-400">{installed ? $t("plugin_details.not_listed") : $t("plugin_manager.elgato.tooltip")}</p>
	{/if}
</Popup>
