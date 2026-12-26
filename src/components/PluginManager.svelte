<script lang="ts">
	import FileArrowUp from "phosphor-svelte/lib/FileArrowUp";
	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";
	import ListedPlugin from "./ListedPlugin.svelte";
	import PluginDetails from "./PluginDetails.svelte";
	import Popup from "./Popup.svelte";

	import { t } from "$lib/i18n";
	import { installedReleases, installedTag, rememberRelease } from "$lib/installedReleases";
	import { getWebserverUrl } from "$lib/ports";
	import { localisations } from "$lib/settings";
	import { actionList, deviceSelector, PRODUCT_NAME } from "$lib/singletons";
	import { discoverQuery, view } from "$lib/view";

	import { invoke } from "@tauri-apps/api/core";
	import { onOpenUrl } from "@tauri-apps/plugin-deep-link";
	import { ask, message, open } from "@tauri-apps/plugin-dialog";

	// @ts-expect-error
	const fetch = window.fetchNative ?? window.fetch;

	$: visible = $view == "discover";
	setInterval(async () => {
		if (visible) installed = await invoke("list_plugins");
	}, 1e3);

	async function installPlugin(name: string, url: string | null, file: string | null, fallback_id: string | null): Promise<boolean> {
		if (
			!file &&
			!(await ask($t("plugin_manager.install.prompt"), {
				title: $t("plugin_manager.install.title", { name }),
				okLabel: $t("dialog.yes"),
				cancelLabel: $t("dialog.no"),
			}))
		)
			return false;
		try {
			await invoke("install_plugin", { url, file, fallback_id });
			message($t("plugin_manager.install.success", { name }), {
				title: $t("plugin_manager.install.success.title", { name }),
				buttons: { ok: $t("dialog.ok") },
			});
			$actionList?.reload();
			installed = await invoke("list_plugins");
			return true;
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.install.error", { name }), buttons: { ok: $t("dialog.ok") } });
			return false;
		}
	}

	let choices: any[] | undefined;
	let choice: number;
	let finishChoice = (_: unknown) => {};
	let cancelChoice = () => {};
	async function chooseAsset(assets: any[]): Promise<any> {
		choices = assets;
		try {
			await new Promise((resolve, reject) => {
				finishChoice = resolve;
				cancelChoice = reject;
			});
		} catch (e) {
			throw e;
		} finally {
			choices = undefined;
			finishChoice = (_: unknown) => {};
			cancelChoice = () => {};
		}
		return assets[choice];
	}

	type GitHubPlugin = {
		name: string;
		author: string;
		repository: string;
		description?: string;
		download_url: string | undefined;
		flags?: {
			ai_assisted?: boolean;
		};
	};
	async function installPluginGitHub(id: string, plugin: GitHubPlugin) {
		if (plugin.download_url) {
			await installPlugin(plugin.name, plugin.download_url, null, id);
			return;
		}

		let endpoint = new URL(plugin.repository);
		endpoint.hostname = "api." + endpoint.hostname;
		endpoint.pathname = "/repos" + endpoint.pathname + "/releases";

		let res;
		try {
			res = await (await fetch(endpoint)).json();
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.install.error", { name: plugin.name }), buttons: { ok: $t("dialog.ok") } });
			return;
		}

		let release = res[0];
		if (release.prerelease && res.find((r: any) => !r.prerelease)) release = res.find((r: any) => !r.prerelease);

		let assets = [];
		for (const asset of release.assets) {
			if (asset.name.toLowerCase().endsWith(".streamdeckplugin") || asset.name.toLowerCase().endsWith(".zip")) {
				assets.push(asset);
			}
		}
		let selected;
		if (assets.length == 1) selected = assets[0];
		else {
			try {
				selected = await chooseAsset(assets);
			} catch {
				return;
			}
		}

		if (!(await installPlugin(plugin.name, selected.browser_download_url, null, id))) return;
		const current = installed.find((v) => shortId(v.id) == id);
		if (!current) return;
		rememberRelease(current.id, release.tag_name, current.version);
		availableUpdates = { ...availableUpdates, [current.id]: false };
	}

	async function installPluginElgato(plugin: any) {
		await installPlugin(plugin.name, `https://plugins.amankhanna.me/rezipped/${plugin.id}.zip`, null, plugin.id);
	}

	async function installPluginFile() {
		const path = await open({ multiple: false, directory: false });
		if (!path) return;
		await installPlugin(path.split(/[\/\\]/).at(-1) ?? path, null, path, null);
	}

	async function removePlugin(plugin: any) {
		if (
			!(await ask($t("plugin_manager.remove.prompt", { name: plugin.name }), {
				title: $t("plugin_manager.remove.title", { name: plugin.name }),
				okLabel: $t("dialog.yes"),
				cancelLabel: $t("dialog.no"),
			}))
		)
			return;
		try {
			await invoke("remove_plugin", { id: plugin.id });
			message($t("plugin_manager.remove.success", { name: plugin.name }), {
				title: $t("plugin_manager.remove.success.title", { name: plugin.name }),
				buttons: { ok: $t("dialog.ok") },
			});
			$actionList?.reload();
			$deviceSelector?.reloadProfiles();
			installed = await invoke("list_plugins");
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.remove.error", { name: plugin.name }), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function isUpdateAvailable(plugin: any): Promise<string | false> {
		const id = plugin.id.endsWith(".sdPlugin") ? plugin.id.slice(0, -9) : plugin.id;
		const cataloguePlugin = plugins[id];
		if (!cataloguePlugin || cataloguePlugin.download_url) return false;

		try {
			const endpoint = new URL(cataloguePlugin.repository);
			endpoint.hostname = "api." + endpoint.hostname;
			endpoint.pathname = "/repos" + endpoint.pathname + "/releases/latest";

			const res = await fetch(endpoint);
			if (!res.ok) return false;
			const release = await res.json();

			const normalizeVersion = (v: string) => v.replace(/^v/, "").replace(/^(\d+\.\d+\.\d+)\.\d+$/, "$1");
			if (installedTag($installedReleases, plugin) == release.tag_name) return false;
			if (normalizeVersion(release.tag_name) != normalizeVersion(plugin.version)) {
				return release.tag_name.replace(/^v/, "");
			} else {
				return false;
			}
		} catch (error) {
			console.warn("Failed to check for plugin update:", error);
			return false;
		}
	}

	let installed: any[] = [];
	(async () => (installed = await invoke("list_plugins")))();

	let plugins: { [id: string]: GitHubPlugin };
	(async () => (plugins = await (await fetch("https://openactionapi.github.io/plugins/catalogue.json")).json()))();

	type ArchivePlugin = { id: string; name: string; author: string };
	let archivePlugins: ArchivePlugin[] | null = null;
	let archiveRequested = false;
	async function loadArchive() {
		if (archiveRequested) return;
		archiveRequested = true;
		try {
			archivePlugins = await (await fetch("https://plugins.amankhanna.me/catalogue.json")).json();
		} catch (error) {
			console.error("Failed to load plugin archive:", error);
			archiveRequested = false;
		}
	}

	let availableUpdates: { [id: string]: string | false } = {};
	let checkedPlugins = new Set<string>();
	$: if (visible && plugins) {
		for (const plugin of installed) {
			if (!checkedPlugins.has(plugin.id)) {
				checkedPlugins.add(plugin.id);
				isUpdateAvailable(plugin).then((version) => (availableUpdates = { ...availableUpdates, [plugin.id]: version }));
			}
		}
	}

	let pluginVersions: { [id: string]: string } = {};
	$: for (const plugin of installed) {
		if (pluginVersions[plugin.id] != plugin.version) {
			checkedPlugins.delete(plugin.id);
			delete availableUpdates[plugin.id];
			availableUpdates = availableUpdates;
			pluginVersions[plugin.id] = plugin.version;
		}
	}

	let query: string = "";
	$: if ($discoverQuery) {
		query = $discoverQuery;
		$discoverQuery = "";
	}

	onOpenUrl((urls: string[]) => {
		if (!urls[0].includes("installPlugin/")) return;
		let id = urls[0].split("installPlugin/")[1];
		if (!plugins[id]) return;
		installPluginGitHub(id, plugins[id]);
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
		installed?: any;
		version?: string;
	};

	const shortId = (id: string) => (id.endsWith(".sdPlugin") ? id.slice(0, -9) : id);

	$: installedEntries = installed
		.map((plugin): Entry => {
			const id = shortId(plugin.id);
			const details = plugins?.[id];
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
	$: archiveEntries = (archivePlugins ?? [])
		.filter(({ id }) => !plugins?.[shortId(id)])
		.map((archive): Entry => ({
			id: shortId(archive.id),
			name: archive.name,
			author: archive.author,
			icon: `https://plugins.amankhanna.me/icons/${archive.id}.png`,
			archive,
			installed: installedById[shortId(archive.id)]?.installed,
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
	$: if (visible && (filter == "archive" || query.trim().length > 1)) loadArchive();

	function matching(entries: Entry[], query: string): Entry[] {
		const terms = query.toLowerCase().trim().split(/\s+/);
		return entries.filter(({ name, author, details }) => terms.every((term) => `${name} ${author} ${details?.description ?? ""}`.toLowerCase().includes(term)));
	}

	$: sections = [
		{ id: "installed", title: $t("plugin_manager.installed"), entries: matching(installedEntries, query), loading: false },
		{ id: "open_source", title: $t("plugin_manager.open_source"), entries: matching(openSourceEntries, query), loading: !plugins },
		{ id: "archive", title: $t("plugin_manager.elgato"), entries: matching(archiveEntries, query), loading: archiveRequested && !archivePlugins },
	].filter(({ id, entries, loading }) => (filter == "all" ? id != "archive" || searching : id == filter) && (entries.length || loading));

	let openId: string | null = null;
	let openArchive = false;
	$: openEntry = openId ? ((openArchive ? archiveEntries : [...openSourceEntries, ...installedEntries]).find(({ id }) => id == openId) ?? null) : null;

	function install({ id, details, archive }: Entry) {
		if (details) installPluginGitHub(id, details);
		else if (archive) installPluginElgato(archive);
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
		{#each sections as { id: section, title, entries, loading } (section)}
			<h2 class="pt-3 pb-3 font-semibold text-xl text-neutral-200">{title}</h2>
			{#if loading}
				<p class="text-neutral-300">{$t(section == "archive" ? "plugin_manager.loading.elgato" : "plugin_manager.loading.open_source")}</p>
			{/if}
			<div class="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-3 pb-4">
				{#each entries as entry (entry.id)}
					<ListedPlugin
						icon={entry.icon}
						name={entry.name}
						detail={section == "installed" ? $t("plugin_details.version", { version: entry.version }) : entry.author}
						description={section == "installed" ? undefined : entry.details?.description}
						installed={section != "installed" && entry.installed != undefined}
						disconnected={section == "installed" && !entry.installed.registered}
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
			remove={() => removePlugin(entry.installed)}
			close={() => (openId = null)}
		/>
	{/key}
{/if}

<Popup show={choices != undefined} title={$t("plugin_manager.choose_asset")} width="28rem" on:close={() => cancelChoice()}>
	<div class="flex flex-col gap-2">
		{#each choices ?? [] as asset, i}
			<button
				class="px-4 py-3 text-left font-medium bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-2xl wrap-anywhere"
				on:click={() => {
					choice = i;
					finishChoice(undefined);
				}}
			>
				{asset.name}
			</button>
		{/each}
	</div>
</Popup>
