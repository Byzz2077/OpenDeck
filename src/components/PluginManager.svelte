<script lang="ts">
	import { type Plugin, shortId } from "$lib/Plugin";

	import FileArrowUp from "phosphor-svelte/lib/FileArrowUp";
	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";
	import ListedPlugin from "./ListedPlugin.svelte";
	import PluginDetails from "./PluginDetails.svelte";
	import Popup from "./Popup.svelte";

	import { confirm, showError, showMessage } from "$lib/dialogs";
	import { fetchLatestRelease, fetchReleases } from "$lib/github";
	import { t } from "$lib/i18n";
	import { installedReleases, installedTag, rememberRelease } from "$lib/installedReleases";
	import { archive, type ArchivePlugin, catalogue } from "$lib/pluginLists";
	import { type Asset, chooseRelease, detailsFromManifest, differentVersion, type GitHubPlugin, installableAssets, newerVersion } from "$lib/pluginUpdates";
	import { getWebserverUrl } from "$lib/ports";
	import { localisations } from "$lib/settings";
	import { actionList, deviceSelector, PRODUCT_NAME } from "$lib/singletons";
	import { discoverQuery, view } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";
	import { onOpenUrl } from "@tauri-apps/plugin-deep-link";
	import { open } from "@tauri-apps/plugin-dialog";
	import { onMount } from "svelte";

	$: visible = $view == "discover";
	$: plugins = $catalogue.value;
	catalogue.load();

	let installed: Plugin[] = [];
	async function reloadInstalled() {
		const current: Plugin[] = await invoke("list_plugins");
		if (JSON.stringify(current) != JSON.stringify(installed)) installed = current;
	}
	onMount(() => {
		reloadInstalled();
		// Plugins connect and disconnect on their own.
		const interval = setInterval(() => visible && reloadInstalled(), 1000);
		return () => clearInterval(interval);
	});

	type Source = { url: string; fallbackId: string } | { file: string };
	async function installPlugin(name: string, source: Source): Promise<boolean> {
		const fromFile = "file" in source;
		if (!fromFile && !(await confirm($t("plugin_manager.install.title", { name }), $t("plugin_manager.install.prompt")))) return false;
		try {
			await invoke("install_plugin", {
				url: fromFile ? null : source.url,
				file: fromFile ? source.file : null,
				fallback_id: fromFile ? null : source.fallbackId,
			});
			showMessage($t("plugin_manager.install.success.title", { name }), $t("plugin_manager.install.success", { name }));
			$actionList?.reload();
			await reloadInstalled();
			return true;
		} catch (error) {
			showError($t("plugin_manager.install.error", { name }), error);
			return false;
		}
	}

	let choice: { assets: Asset[]; choose: (asset: Asset | undefined) => void } | undefined;
	/** Lets the user choose one of several files. */
	async function chooseAsset(assets: Asset[]): Promise<Asset | undefined> {
		const chosen = await new Promise<Asset | undefined>((choose) => (choice = { assets, choose }));
		choice = undefined;
		return chosen;
	}

	async function installPluginGitHub(id: string, plugin: GitHubPlugin) {
		if (plugin.download_url) {
			await installPlugin(plugin.name, { url: plugin.download_url, fallbackId: id });
			return;
		}

		let release;
		let assets: Asset[];
		try {
			release = chooseRelease(await fetchReleases(plugin.repository));
			assets = release ? installableAssets(release) : [];
			if (!release || !assets.length) throw new Error($t("plugin_manager.install.no_release"));
		} catch (error) {
			showError($t("plugin_manager.install.error", { name: plugin.name }), error);
			return;
		}

		const asset = assets.length == 1 ? assets[0] : await chooseAsset(assets);
		if (!asset || !(await installPlugin(plugin.name, { url: asset.browser_download_url, fallbackId: id }))) return;
		const current = installed.find((plugin) => shortId(plugin.id) == id);
		if (!current) return;
		rememberRelease(current.id, release.tag_name, current.version);
		availableUpdates = { ...availableUpdates, [current.id]: false };
	}

	async function installPluginFile() {
		const file = await open({ multiple: false, directory: false });
		if (file) await installPlugin(file.split(/[\/\\]/).at(-1) ?? file, { file });
	}

	async function removePlugin({ id, name }: Plugin) {
		if (!(await confirm($t("plugin_manager.remove.title", { name }), $t("plugin_manager.remove.prompt", { name })))) return;
		try {
			await invoke("remove_plugin", { id });
			showMessage($t("plugin_manager.remove.success.title", { name }), $t("plugin_manager.remove.success", { name }));
			$actionList?.reload();
			$deviceSelector?.reloadProfiles();
			await reloadInstalled();
		} catch (error) {
			showError($t("plugin_manager.remove.error", { name }), error);
		}
	}

	async function findUpdate(plugin: Plugin): Promise<string | false> {
		const listed = plugins?.[shortId(plugin.id)];
		const details = listed ?? detailsFromManifest(plugin);
		if (!details || details.download_url) return false;
		try {
			const release = await fetchLatestRelease(details.repository);
			if (installedTag($installedReleases, plugin) == release.tag_name) return false;
			return listed ? differentVersion(release, plugin) : newerVersion(release, plugin);
		} catch (error) {
			console.warn("Failed to check for plugin update:", error);
			return false;
		}
	}

	let availableUpdates: { [id: string]: string | false } = {};
	/** The versions that updates were searched for. */
	const checkedVersions: { [id: string]: string } = {};
	$: if (visible && plugins) installed.forEach(checkForUpdate);
	async function checkForUpdate(plugin: Plugin) {
		if (checkedVersions[plugin.id] == plugin.version) return;
		checkedVersions[plugin.id] = plugin.version;
		availableUpdates = { ...availableUpdates, [plugin.id]: false };
		const version = await findUpdate(plugin);
		if (checkedVersions[plugin.id] == plugin.version) availableUpdates = { ...availableUpdates, [plugin.id]: version };
	}

	let query: string = "";
	$: if ($discoverQuery) {
		query = $discoverQuery;
		$discoverQuery = "";
	}

	onOpenUrl(async ([url]) => {
		const id = url?.split("installPlugin/")[1];
		const plugin = id && (await catalogue.load())?.[id];
		if (plugin) installPluginGitHub(id, plugin);
	});

	const TACTO_ID = "us.rivul.tacto";
	const TACTO: GitHubPlugin = {
		name: "Tacto Connect",
		author: "Rivulus",
		repository: "https://github.com/RivulusLive/tacto-desktop",
		download_url: undefined,
	};

	type Entry = {
		id: string;
		name: string;
		author: string;
		icon: string;
		details?: GitHubPlugin;
		archive?: ArchivePlugin;
		installed?: Plugin;
		version?: string;
	};

	$: installedEntries = installed
		.map((plugin) => {
			const id = shortId(plugin.id);
			const details = plugins?.[id] ?? detailsFromManifest(plugin);
			return {
				id,
				name: $localisations?.[plugin.id]?.Name ?? plugin.name,
				author: details?.author ?? plugin.author ?? "",
				icon: getWebserverUrl(plugin.icon),
				details,
				installed: plugin,
				version: installedTag($installedReleases, plugin)?.replace(/^v/, "") ?? plugin.version,
			};
		})
		.sort((a, b) => Number(b.installed.builtin) - Number(a.installed.builtin) || a.name.localeCompare(b.name));
	$: installedById = Object.fromEntries(installedEntries.map((entry) => [entry.id, entry]));

	$: openSourceEntries = Object.entries({ ...plugins, ...(plugins ? { [TACTO_ID]: TACTO } : {}) }).map(([id, details]): Entry => ({
		id,
		name: details.name,
		author: details.author,
		icon: id == TACTO_ID ? "https://tacto.live/icon-192.png" : `https://openactionapi.github.io/plugins/icons/${id}.png`,
		details,
		installed: installedById[id]?.installed,
	}));
	// Plugins that are also in the open-source list are only shown there, as that version is newer.
	$: archiveEntries = ($archive.value ?? [])
		.filter(({ id }) => !plugins?.[shortId(id)])
		.map((plugin): Entry => ({
			id: shortId(plugin.id),
			name: plugin.name,
			author: plugin.author,
			icon: `https://plugins.amankhanna.me/icons/${plugin.id}.png`,
			archive: plugin,
			installed: installedById[shortId(plugin.id)]?.installed,
		}));

	type Filter = "all" | "installed" | "open_source" | "archive";
	let filter: Filter = "all";
	$: filters = [
		{ id: "all", label: $t("plugin_manager.filter.all") },
		{ id: "installed", label: $t("plugin_manager.filter.installed") },
		{ id: "open_source", label: $t("plugin_manager.filter.open_source") },
		{ id: "archive", label: $t("plugin_manager.filter.archive") },
	] satisfies { id: Filter; label: string }[];

	$: searching = query.trim() != "";
	// The archive is large, so it is only loaded once it is needed.
	$: if (visible && (filter == "archive" || query.trim().length > 1)) archive.load();

	function matching(entries: Entry[], query: string): Entry[] {
		const terms = query.toLowerCase().trim().split(/\s+/);
		return entries.filter(({ name, author, details }) => terms.every((term) => `${name} ${author} ${details?.description ?? ""}`.toLowerCase().includes(term)));
	}

	$: sections = [
		{ id: "installed", title: $t("plugin_manager.installed"), entries: matching(installedEntries, query), status: "loaded" },
		{ id: "open_source", title: $t("plugin_manager.open_source"), entries: matching(openSourceEntries, query), status: $catalogue.status },
		{ id: "archive", title: $t("plugin_manager.elgato"), entries: matching(archiveEntries, query), status: $archive.status },
	].filter(({ id, entries, status }) => (filter == "all" ? id != "archive" || searching : id == filter) && (entries.length || status != "loaded"));

	let openId: string | null = null;
	let openArchive = false;
	let openEntry: Entry | null;
	$: openEntry = openId ? ((openArchive ? archiveEntries : [...openSourceEntries, ...installedEntries]).find(({ id }) => id == openId) ?? null) : null;

	function install({ id, details, archive }: Entry) {
		if (details) installPluginGitHub(id, details);
		else if (archive) installPlugin(archive.name, { url: `https://plugins.amankhanna.me/rezipped/${archive.id}.zip`, fallbackId: archive.id });
	}
</script>

<section class="flex flex-col grow min-h-0" class:hidden={!visible} aria-label={$t("view.discover")}>
	<div class="flex flex-row flex-wrap shrink-0 items-center gap-3 px-6 pt-5 pb-4">
		<h1 class="mr-2 font-bold text-4xl tracking-tight text-neutral-200">{$t("view.discover")}</h1>
		<div
			class="flex flex-row grow items-center gap-2.5 min-w-56 h-12 px-4 bg-neutral-900 rounded-2xl focus-within:outline-solid focus-within:outline-2 focus-within:outline-(--accent)"
		>
			<MagnifyingGlass size="18" class="shrink-0 text-neutral-300" />
			<input
				bind:value={query}
				class="w-full h-full text-neutral-200"
				placeholder={$t("plugin_manager.search")}
				aria-label={$t("plugin_manager.search")}
				type="search"
				spellcheck="false"
			/>
		</div>
		<button
			class="flex flex-row items-center gap-2 h-12 px-4 font-medium text-neutral-200 bg-neutral-900 hover:bg-neutral-700 transition-colors rounded-2xl"
			on:click={installPluginFile}
		>
			<FileArrowUp size="20" />
			{$t("plugin_manager.install_from_file")}
		</button>
		<div class="flex flex-row flex-wrap gap-2 w-full" role="group">
			{#each filters as { id, label }}
				<button
					class="h-10 px-4 font-medium rounded-full transition-colors {filter == id
						? 'bg-neutral-200 text-neutral-800'
						: 'bg-neutral-900 hover:bg-neutral-700 text-neutral-200'}"
					on:click={() => (filter = id)}
					aria-pressed={filter == id}
				>
					{label}
				</button>
			{/each}
		</div>
	</div>

	<div class="grow min-h-0 px-6 pb-6 overflow-auto">
		{#each sections as { id: section, title, entries, status } (section)}
			<h2 class="pt-3 pb-3 font-semibold text-xl text-neutral-200">{title}</h2>
			{#if status == "loading"}
				<p class="text-neutral-300">{$t(section == "archive" ? "plugin_manager.loading.elgato" : "plugin_manager.loading.open_source")}</p>
			{:else if status == "failed"}
				<div class="flex flex-row items-center gap-4 pb-3 text-neutral-300">
					{$t("plugin_manager.loading.failed")}
					<button class="popup-button" on:click={() => (section == "archive" ? archive : catalogue).load()}>{$t("plugin_manager.loading.retry")}</button>
				</div>
			{/if}
			<div class="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-3 pb-4">
				{#each entries as entry (entry.id)}
					<ListedPlugin
						icon={entry.icon}
						name={entry.name}
						detail={section == "installed" ? $t("plugin_details.version", { version: entry.version }) : entry.author}
						description={section == "installed" ? undefined : entry.details?.description}
						installed={section != "installed" && entry.installed != undefined}
						disconnected={section == "installed" && !entry.installed?.registered}
						update={entry.installed ? availableUpdates[entry.installed.id] : undefined}
						on:click={() => {
							openArchive = section == "archive";
							openId = entry.id;
						}}
					/>
				{/each}
			</div>
		{:else}
			<p class="py-6 text-neutral-300">{$t("plugin_manager.no_results")}</p>
		{/each}
		<p class="pt-2 text-sm text-neutral-300">{$t("plugin_manager.warning", { PRODUCT_NAME })}</p>
	</div>
</section>

{#if openEntry}
	{@const entry = openEntry}
	{#key entry.id}
		<PluginDetails
			name={entry.name}
			author={entry.author}
			icon={entry.icon}
			details={entry.details}
			installed={entry.installed}
			version={installedById[entry.id]?.version}
			update={entry.installed ? availableUpdates[entry.installed.id] : undefined}
			install={entry.details || entry.archive ? () => install(entry) : undefined}
			remove={() => entry.installed && removePlugin(entry.installed)}
			close={() => (openId = null)}
		/>
	{/key}
{/if}

<Popup show={choice != undefined} title={$t("plugin_manager.choose_asset")} width="28rem" on:close={() => choice?.choose(undefined)}>
	<div class="flex flex-col gap-2">
		{#each choice?.assets ?? [] as asset}
			<button
				class="px-4 py-3 text-left font-medium bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-2xl wrap-anywhere"
				on:click={() => choice?.choose(asset)}
			>
				{asset.name}
			</button>
		{/each}
	</div>
</Popup>
