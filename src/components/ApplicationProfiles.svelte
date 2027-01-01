<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { ProfileSection } from "$lib/profileNames";

	import Popup from "./Popup.svelte";
	import ProfileOptions from "./ProfileOptions.svelte";

	import { t } from "$lib/i18n";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy } from "svelte";

	/** Lets the user choose profiles that are opened along with applications. */
	export let show: boolean;
	export let device: DeviceInfo;
	export let sections: ProfileSection[];

	/** Stands for every application without a profile of its own. */
	const DEFAULT = "opendeck_default";

	let applications: string[] = [];
	let chosen: { [application: string]: { [device: string]: string } } = {};

	// Applications are only looked for while this is open, and changes to profiles can have changed these as well.
	$: invoke("set_application_manager_open", { open: show });
	$: if (show) load();
	async function load() {
		[applications, chosen] = await Promise.all([invoke<typeof applications>("get_applications"), invoke<typeof chosen>("get_application_profiles")]);
	}

	const unlisten = listen("applications", ({ payload }: { payload: string[] }) => (applications = payload));
	onDestroy(async () => {
		invoke("set_application_manager_open", { open: false });
		(await unlisten)();
	});

	$: assigned = Object.keys(chosen)
		.filter((application) => chosen[application][device.id])
		.sort((a, b) => Number(b == DEFAULT) - Number(a == DEFAULT) || a.localeCompare(b));
	$: unassigned = applications.filter((application) => !assigned.includes(application));
	$: nameOf = (application: string) => (application == DEFAULT ? $t("profile_manager.default_profile") : application);

	async function choose(application: string, profile: string) {
		const { [device.id]: _, ...others } = chosen[application] ?? {};
		chosen = { ...chosen, [application]: profile ? { ...others, [device.id]: profile } : others };
		await invoke("set_application_profiles", { value: Object.fromEntries(Object.entries(chosen).filter(([_, devices]) => Object.keys(devices).length)) });
	}

	let newApplication = "";
	let newProfile = "";
	$: if (newApplication && newProfile) {
		choose(newApplication, newProfile);
		newApplication = newProfile = "";
	}
</script>

<Popup {show} title={$t("profile_manager.application_profiles")} width="40rem" on:close>
	<p class="mb-4 text-sm text-neutral-400">
		{$t("profile_manager.application_profiles.hint.1")}
		{$t("profile_manager.application_profiles.hint.2")}
	</p>

	<table class="w-full text-neutral-300 divide-y divide-neutral-700!">
		{#each assigned as application (application)}
			<tr class="h-12">
				<td>{nameOf(application)}:</td>
				<td class="select-wrapper">
					<select
						value={chosen[application][device.id]}
						on:change={(event) => choose(application, event.currentTarget.value)}
						class="w-full"
						aria-label={$t("profile_manager.application_profiles.aria", { name: nameOf(application) })}
					>
						<ProfileOptions {sections} />
						<option disabled>──────────</option>
						<option value="">{$t("profile_manager.remove_application")}</option>
					</select>
				</td>
			</tr>
		{/each}
		<tr class="h-12">
			<td class="w-48 pr-3">
				<div class="select-wrapper">
					<select bind:value={newApplication} class="w-full" aria-label={$t("profile_manager.select_application")}>
						<option disabled value="">{$t("profile_manager.select_application.placeholder")}</option>
						{#if !assigned.includes(DEFAULT)}
							<option value={DEFAULT}>{nameOf(DEFAULT)}</option>
							{#if unassigned.length}
								<option disabled>──────────</option>
							{/if}
						{/if}
						{#each unassigned as application (application)}
							<option value={application}>{application}</option>
						{/each}
					</select>
				</div>
			</td>
			<td class="w-96 select-wrapper">
				<select bind:value={newProfile} class="w-full" aria-label={$t("profile_manager.select_profile")}>
					<option disabled value="">{$t("profile_manager.select_profile.placeholder")}</option>
					<ProfileOptions {sections} />
				</select>
			</td>
		</tr>
	</table>
</Popup>
