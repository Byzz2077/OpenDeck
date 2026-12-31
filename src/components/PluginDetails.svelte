<script lang="ts">
	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";
	import DownloadSimple from "phosphor-svelte/lib/DownloadSimple";
	import Robot from "phosphor-svelte/lib/Robot";
	import Popup from "./Popup.svelte";

	import { t } from "$lib/i18n.ts";
	import { settings } from "$lib/settings";
	import "$lib/shims.ts";

	import { invoke } from "@tauri-apps/api/core";
	import DOMPurify from "dompurify";
	import { marked } from "marked";
	import markedAlert from "marked-alert";
	import { baseUrl } from "marked-base-url";
	import { onMount } from "svelte";

	type Installed = { id: string; name: string; version: string; icon: string; builtin: boolean; registered: boolean; has_settings_interface: boolean };
	type Details = {
		repository: string;
		name: string;
		author: string;
		description?: string;
		download_url: string | undefined;
		flags?: { ai_assisted?: boolean };
	};

	export let name: string;
	export let author: string = "";
	export let icon: string;
	/** Where the plugin comes from, if it is in the open-source plugin list or its manifest has a link to GitHub. */
	export let details: Details | undefined = undefined;
	export let installed: Installed | undefined = undefined;
	export let version: string = installed?.version ?? "";
	export let update: string | false | undefined = undefined;

	export let install: (() => void) | undefined = undefined;
	export let remove: () => void;
	export let close: () => void;

	const owner = details?.repository.split("/")[3];

	let readme = "";
	let downloadCount = 0;

	// @ts-expect-error
	const fetch = window.fetchNative ?? window.fetch;

	async function getReadme(repo: string): Promise<string> {
		const renderer = new marked.Renderer();
		renderer.link = function (token) {
			const rendered = marked.Renderer.prototype.link.call(this, token);
			return rendered.replace("<a", `<a target="_blank" `);
		};
		marked.use({ renderer });
		const urls = [
			"https://raw.githubusercontent.com/" + repo + "/main/README.md",
			"https://raw.githubusercontent.com/" + repo + "/main/readme.md",
			"https://raw.githubusercontent.com/" + repo + "/master/README.md",
			"https://raw.githubusercontent.com/" + repo + "/master/readme.md",
		];
		for (const url of urls) {
			const response = await fetch(url);
			if (response.ok) {
				marked.use(markedAlert());
				marked.use(baseUrl(url));
				return await marked.parse(DOMPurify.sanitize(await response.text()).replace(/<a/g, '<a target="_blank" '));
			}
		}
		return await marked.parse($t("plugin_details.readme.not_found", { repo }));
	}

	function handleReadmeClick(event: MouseEvent | KeyboardEvent) {
		const link = (event.target as HTMLElement).closest("a");
		if (link && link.href) {
			event.preventDefault();
			window.open(link.href);
		}
	}

	onMount(async () => {
		if (!details) return;
		readme = `<strong>${$t("plugin_details.loading")}</strong>`;
		const repo = details.repository.split("/")[3] + "/" + details.repository.split("/")[4];

		readme = await getReadme(repo);

		const releasesResponse = await fetch("https://api.github.com/repos/" + repo + "/releases");
		const releases = await releasesResponse.json();
		if (!Array.isArray(releases)) return;
		for (const release of releases) {
			for (const asset of release.assets) {
				downloadCount += asset.download_count;
			}
		}
	});
</script>

<Popup show label={$t("plugin_details.title", { name })} on:close={close}>
	<div slot="header" class="flex flex-row items-center gap-4">
		<img src={icon} alt="" class="shrink-0 w-20 h-20 object-cover bg-key rounded-3xl" />
		<div class="min-w-0">
			<h2 class="font-bold text-2xl leading-tight">{name}</h2>
			<div class="flex flex-row flex-wrap items-center gap-x-3 gap-y-1 mt-1 text-neutral-400">
				{#if owner}
					<button class="flex flex-row items-center gap-1.5 hover:underline" on:click={() => window.open("https://github.com/" + owner)}>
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
			<button class="popup-button" on:click={() => invoke("open_url", { url: details?.download_url ?? details?.repository + "/releases/latest" })}>
				<ArrowSquareOut size={18} />
				GitHub
			</button>
		{/if}
		{#if installed && !installed.builtin}
			<button class="popup-button text-red-400!" on:click={remove}>{$t("plugin_manager.remove")}</button>
		{/if}
	</div>

	{#if details}
		<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
		<div
			class="p-5 plugin-readme text-neutral-300 bg-neutral-800 rounded-2xl wrap-anywhere"
			on:click={handleReadmeClick}
			on:keyup={handleReadmeClick}
			role="region"
		>
			{@html readme}
		</div>
	{:else}
		<p class="text-neutral-400">{installed ? $t("plugin_details.not_listed") : $t("plugin_manager.elgato.tooltip")}</p>
	{/if}
</Popup>
