<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Browsers from "phosphor-svelte/lib/Browsers";
	import Copy from "phosphor-svelte/lib/Copy";
	import Pencil from "phosphor-svelte/lib/Pencil";
	import DeleteButton from "./DeleteButton.svelte";
	import Popup from "./Popup.svelte";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { t } from "$lib/i18n";
	import { changeProfiles, loadProfiles, otherProfile, type ProfileChange, profileLists } from "$lib/profileLists";
	import { fullName, groupProfiles, type ProfileGroup, profileName, type ProfileSection } from "$lib/profileNames";
	import { loadPreviews, profilePreviews, updatePreview } from "$lib/profilePreviews";
	import { inspectedInstance, inspectedParentAction, profileRevision } from "$lib/propertyInspector";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { message } from "@tauri-apps/plugin-dialog";
	import { onDestroy } from "svelte";

	let value: string;
	async function load(device: DeviceInfo) {
		await loadProfiles(device.id);
		profile = await invoke("get_selected_profile", { device: device.id });
		oldValue = value = profile.id;
	}

	export let device: DeviceInfo;
	load(device);

	export let profile: Profile;
	let switchSeq = 0;
	let lastSwitch: Promise<void> = Promise.resolve();
	/** Opens a profile, and waits until it has been loaded or another one was requested. */
	export function setProfile(id: string): Promise<void> {
		if (!device || !id) return Promise.resolve();
		oldValue = value = id;
		const seq = ++switchSeq;
		// One at a time, as the backend does not keep the order of simultaneous requests. Only the latest one matters.
		const current = lastSwitch.then(() => (seq == switchSeq ? loadProfile(id, seq) : undefined));
		lastSwitch = current.catch((error) => {
			console.error(`Failed to open profile ${id}`, error);
			if (seq == switchSeq && profile) oldValue = value = profile.id;
		});
		return lastSwitch;
	}

	async function loadProfile(id: string, seq: number) {
		const previous = profile?.id;
		await invoke("set_selected_profile", { device: device.id, id });
		const selected: Profile = await invoke("get_selected_profile", { device: device.id });
		if (seq != switchSeq) return;
		// The open multi or toggle action belongs to the previous profile.
		if (previous != id) $inspectedParentAction = null;
		profile = selected;
		if (previous && previous != id) loadPreviews(device.id, [previous]);

		$inspectedInstance = null;
	}

	listen("rerender_images", async () => {
		try {
			profile = await invoke("get_selected_profile", { device: device.id });
		} catch {}
	});

	listen("profiles_changed", async () => {
		$inspectedInstance = $inspectedParentAction = null;
		previewedIds = "";
		await load(device);
		$profileRevision++;
	});

	$: list = $profileLists[device.id] ?? [];
	// These refer to pages, which may have been deleted or sorted.
	$: if (list) loadApplicationProfiles();
	async function loadApplicationProfiles() {
		applicationProfiles = await invoke("get_application_profiles");
	}

	async function change(change: ProfileChange): Promise<string | undefined> {
		try {
			return await changeProfiles(device.id, change);
		} catch (error: any) {
			message(String(error?.message ?? error), { title: $t("profile_manager.failed"), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function create() {
		const name = nameInput.value.trim();
		if (!name) return;
		const id = await change({ type: "create", name });
		if (!id) return;
		nameInput.value = "";
		showPopup = false;
		await setProfile(id);
	}

	/** Deletes a profile with all of its pages. */
	async function deleteProfile({ pages }: ProfileGroup) {
		const ids = pages.map(({ id }) => id);
		const other = otherProfile(list, ids);
		if (ids.includes(value) && other) await setProfile(other);
		await change({ type: "delete", pages: ids });
	}

	/** The first page of the profile that is being renamed. */
	let renaming: string | null = null;
	let newName: string = "";

	async function rename(group: ProfileGroup) {
		if (renaming != group.pages[0].id) return;
		renaming = null;
		if (newName.trim() && newName != fullName(group)) await change({ type: "rename", id: group.pages[0].id, name: newName });
	}

	const focus = (input: HTMLInputElement) => input.select();

	let oldValue: string;
	$: {
		if (value && value != oldValue) setProfile(value);
	}

	let showPopup: boolean = false;
	let nameInput: HTMLInputElement;

	let showApplicationManager: boolean = false;
	let applications: string[];
	let applicationProfiles: { [appName: string]: { [device: string]: string } };
	(async () => {
		applications = await invoke("get_applications");
	})();
	listen("applications", ({ payload }: { payload: string[] }) => (applications = payload));
	$: invoke("set_application_manager_open", { open: showApplicationManager });
	onDestroy(() => invoke("set_application_manager_open", { open: false }));
	let applicationsAddAppName: string = "opendeck_select_application";
	let applicationsAddProfile: string = "opendeck_select_profile";
	$: {
		if (applicationsAddAppName != "opendeck_select_application" && applicationsAddProfile != "opendeck_select_profile") {
			applicationProfiles[applicationsAddAppName] ||= {};
			applicationProfiles[applicationsAddAppName][device.id] = applicationsAddProfile;
			applicationsAddAppName = "opendeck_select_application";
			applicationsAddProfile = "opendeck_select_profile";
		}
	}
	$: {
		if (applicationProfiles) {
			applicationProfiles = Object.fromEntries(
				Object.entries(applicationProfiles).filter(([_, devices]) => Object.values(devices).filter((v) => v).length != 0),
			);
			invoke("set_application_profiles", { value: applicationProfiles });
		}
	}

	export let sections: ProfileSection[] = [];
	$: sections = groupProfiles(list);
	$: groups = sections.flatMap(({ groups }) => groups);

	// Everything is only loaded again if profiles were added or removed.
	let previewedIds = "";
	$: {
		const ids = list.flatMap(({ pages }) => pages.map(({ id }) => id)).sort();
		if (ids.join("\n") != previewedIds) {
			previewedIds = ids.join("\n");
			loadPreviews(device.id, ids);
		}
	}
	$: if (profile) updatePreview(device.id, profile);

	/** Opens a profile if it is not open yet. */
	export async function openProfile(id: string) {
		if (profile?.id != id || value != id) await setProfile(id);
	}
</script>

<div class="flex flex-row shrink-0 gap-2 pl-5">
	<button
		class="flex shrink-0 self-center justify-center items-center w-12 h-12 mt-2 mb-4 text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-2xl"
		on:click={() => (showPopup = true)}
		title={$t("profile_manager.edit")}
		aria-label={$t("profile_manager.edit")}
	>
		<Pencil size="20" />
	</button>

	<!-- The space for the scrollbar is always reserved, so the bar keeps its height when it appears. -->
	<nav
		class="flex flex-row grow items-center gap-2 min-w-0 pt-2 pb-1.5 pr-5 overflow-x-scroll"
		aria-label={$t("profile_manager.label")}
		on:wheel={(event) => {
			if (!event.deltaX) event.currentTarget.scrollLeft += event.deltaY;
		}}
	>
		{#each sections as { folder, groups } (folder)}
			{#if folder}
				<h2 class="shrink-0 pl-2 text-sm font-medium text-neutral-300">{folder}</h2>
			{/if}
			{#each groups as { name, pages } (pages[0].id)}
				{@const active = pages.some(({ id }) => id == value)}
				{@const shown = active ? value : pages[0].id}
				<button
					class="flex flex-row flex-1 shrink-0 items-center gap-3 min-w-fit max-w-64 p-2 pr-3 text-left font-semibold rounded-2xl transition-transform hover:-translate-y-0.5 active:scale-95 {active
						? 'bg-(--accent) text-neutral-800'
						: 'bg-black/35 text-neutral-200'}"
					on:click={() => {
						if (!active) value = pages[0].id;
					}}
					aria-current={active}
				>
					<ProfilePreview {device} profile={$profilePreviews[device.id]?.[shown]} />
					<span class="whitespace-nowrap">{name}</span>
				</button>
			{/each}
		{/each}
	</nav>
</div>

<Popup show={showPopup} title="{device.name} {$t('profile_manager.profiles')}" width="36rem" on:close={() => (showPopup = false)}>
	<form class="flex flex-row gap-2 mt-2 mb-3" on:submit|preventDefault={create}>
		<input
			bind:this={nameInput}
			class="grow min-w-0 h-11 px-4 text-neutral-200 bg-neutral-700 rounded-2xl"
			placeholder={$t("profile_manager.create.placeholder")}
			aria-label={$t("profile_manager.create.label")}
			spellcheck="false"
		/>
		<button class="h-11 px-5 font-semibold text-neutral-800 bg-(--accent) rounded-2xl">{$t("profile_manager.create")}</button>
		<button
			type="button"
			class="grid place-items-center w-11 h-11 text-neutral-200 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-2xl"
			on:click={() => (showApplicationManager = true)}
			title={$t("profile_manager.application_profiles")}
			aria-label={$t("profile_manager.application_profiles")}
		>
			<Browsers size={22} />
		</button>
	</form>

	<ul class="flex flex-col gap-1">
		{#each sections as section (section.folder)}
			{#if section.folder}
				<li><h4 class="px-3 pt-3 pb-1 text-sm font-semibold text-neutral-400">{section.folder}</h4></li>
			{/if}
			{#each section.groups as group (group.pages[0].id)}
				{@const id = group.pages[0].id}
				{@const active = group.pages.some((page) => page.id == value)}
				<li class="flex flex-row items-center gap-3 p-2 pr-3 rounded-2xl {active ? 'bg-neutral-700' : 'hover:bg-neutral-700/50'}" data-profile={id}>
					<button class="shrink-0 rounded-xl" on:click={() => !active && setProfile(id)} aria-label={group.name} aria-pressed={active}>
						<ProfilePreview {device} profile={$profilePreviews[device.id]?.[active ? value : id]} cell={72 / device.columns} />
					</button>
					{#if renaming == id}
						<input
							use:focus
							bind:value={newName}
							class="grow min-w-0 h-9 px-3 text-neutral-200 bg-neutral-600 rounded-xl"
							placeholder={$t("profile_manager.create.placeholder")}
							aria-label={$t("profile_manager.create.label")}
							spellcheck="false"
							on:blur={() => rename(group)}
							on:keydown={(event) => {
								if (event.key == "Enter") rename(group);
								if (event.key != "Escape") return;
								event.stopPropagation();
								renaming = null;
							}}
						/>
					{:else}
						<button class="min-w-0 text-left font-semibold text-neutral-200 truncate" on:click={() => !active && setProfile(id)}>{group.name}</button>
						{#if group.pages.length > 1}
							<div class="flex flex-row flex-wrap gap-1" role="group" aria-label={$t("pages.label")}>
								{#each group.pages as page (page.id)}
									<button
										class="grid place-items-center min-w-7 h-7 text-xs font-bold rounded-full transition-colors {page.id == value
											? 'bg-(--accent) text-neutral-800'
											: 'bg-neutral-600 hover:bg-neutral-500 text-neutral-200'}"
										on:click={() => setProfile(page.id)}
										title={page.title || $t("pages.n", { n: page.number })}
										aria-label="{group.name}, {$t('pages.n', { n: page.number })}"
									>
										{page.number}
									</button>
								{/each}
							</div>
						{/if}
						<span class="grow"></span>
						<button
							class="shrink-0 grid place-items-center w-8 h-8 text-neutral-400 hover:text-neutral-200 rounded-full"
							on:click={() => {
								newName = fullName(group);
								renaming = id;
							}}
							title={$t("profile_manager.rename")}
							aria-label="{$t('profile_manager.rename')}: {group.name}"
						>
							<Pencil size="18" />
						</button>
						<button
							class="shrink-0 grid place-items-center w-8 h-8 text-neutral-400 hover:text-neutral-200 rounded-full"
							on:click={() => change({ type: "duplicate", id, name: fullName(group) + $t("profile_manager.duplicate.suffix") })}
							title={$t("profile_manager.duplicate")}
							aria-label="{$t('profile_manager.duplicate')}: {group.name}"
						>
							<Copy size="18" />
						</button>
						<DeleteButton
							label="{$t('profile_manager.delete')}: {group.name}"
							disabled={groups.length < 2}
							class="text-neutral-400 hover:text-neutral-200"
							on:delete={() => deleteProfile(group)}
						/>
					{/if}
				</li>
			{/each}
		{/each}
	</ul>
</Popup>

<Popup show={showApplicationManager} title={$t("profile_manager.application_profiles")} width="40rem" on:close={() => (showApplicationManager = false)}>
	<p class="mb-4 text-sm text-neutral-400">
		{$t("profile_manager.application_profiles.hint.1")}
		{$t("profile_manager.application_profiles.hint.2")}
	</p>

	<table class="w-full text-neutral-300 divide-y divide-neutral-700!">
		{#each Object.entries(applicationProfiles).sort( (a, b) => (a[0] == "opendeck_default" ? -1 : b[0] == "opendeck_default" ? 1 : a[0].localeCompare(b[0])), ) as [appName, devices]}
			{#if devices[device.id]}
				<tr class="h-12">
					<td>{appName == "opendeck_default" ? $t("profile_manager.default_profile") : appName}:</td>
					<td class="select-wrapper">
						<select
							bind:value={applicationProfiles[appName][device.id]}
							class="w-full"
							aria-label={$t("profile_manager.application_profiles.aria", {
								name: appName == "opendeck_default" ? $t("profile_manager.default_profile") : appName,
							})}
						>
							{#each sections as { folder, groups } (folder)}
								<optgroup label={folder || $t("profile_manager.profiles")}>
									{#each groups.flatMap(({ pages }) => pages) as { id } (id)}
										<option value={id}>{profileName(id, list)}</option>
									{/each}
								</optgroup>
							{/each}
							<option disabled>──────────</option>
							<option value={undefined}>{$t("profile_manager.remove_application")}</option>
						</select>
					</td>
				</tr>
			{/if}
		{/each}
		<tr class="h-12">
			<td class="w-48 select-wrapper">
				<select bind:value={applicationsAddAppName} class="w-full" aria-label={$t("profile_manager.select_application")}>
					<option selected disabled value="opendeck_select_application">{$t("profile_manager.select_application.placeholder")}</option>
					{#if !applicationProfiles["opendeck_default"] || !applicationProfiles["opendeck_default"][device.id]}
						<option value="opendeck_default">{$t("profile_manager.default_profile")}</option>
						{#if applications.filter((appName) => !applicationProfiles[appName] || !applicationProfiles[appName][device.id]).length > 0}
							<option disabled>──────────</option>
						{/if}
					{/if}
					{#each applications as appName}
						{#if !applicationProfiles[appName] || !applicationProfiles[appName][device.id]}
							<option value={appName}>{appName}</option>
						{/if}
					{/each}
				</select>
			</td>
			<td class="w-96 select-wrapper">
				<select bind:value={applicationsAddProfile} class="w-full" aria-label={$t("profile_manager.select_profile")}>
					<option selected disabled value="opendeck_select_profile">{$t("profile_manager.select_profile.placeholder")}</option>
					{#each sections as { folder, groups } (folder)}
						<optgroup label={folder || $t("profile_manager.profiles")}>
							{#each groups.flatMap(({ pages }) => pages) as { id } (id)}
								<option value={id}>{profileName(id, list)}</option>
							{/each}
						</optgroup>
					{/each}
				</select>
			</td>
		</tr>
	</table>
</Popup>
