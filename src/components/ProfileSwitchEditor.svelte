<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import CaretDown from "phosphor-svelte/lib/CaretDown";
	import ProfilePreview from "./ProfilePreview.svelte";

	import { assistant, findDraft } from "$lib/assistant";
	import { t } from "$lib/i18n";
	import { parseContext } from "$lib/keyPanel";
	import { loadProfiles, profileLists } from "$lib/profileLists";
	import { PREVIOUS_PAGE, PROFILE_SWITCH } from "$lib/profileLinks";
	import { findPage, groupProfiles, profileName } from "$lib/profileNames";
	import { loadPreviews, profilePreviews } from "$lib/profilePreviews";

	import { invoke } from "@tauri-apps/api/core";

	/** An instance of an action of the starter pack that opens profiles or pages. */
	export let instance: ActionInstance;
	export let device: DeviceInfo;
	export let devices: { [id: string]: DeviceInfo };

	type Settings = { device?: string; profile?: string; hold?: string; anticlockwise?: string; clockwise?: string };
	type Gesture = Exclude<keyof Settings, "device">;

	const DEFAULT_PROFILE = "Default";

	let settings: Settings;
	$: settings = instance.settings ?? {};
	// Which page is opened does not have to be chosen, only what else can be done.
	$: isPageButton = instance.action.uuid != PROFILE_SWITCH;
	$: heldByDefault = instance.action.uuid == PREVIOUS_PAGE ? DEFAULT_PROFILE : undefined;
	// What is opened until something else is chosen. Nothing is opened if the user has emptied it.
	$: opened = { profile: DEFAULT_PROFILE, anticlockwise: DEFAULT_PROFILE, clockwise: DEFAULT_PROFILE, hold: heldByDefault, ...settings } satisfies Settings;
	$: ({ context, index } = parseContext(instance.context));

	$: targetId = settings.device ?? device.id;
	$: target = devices[targetId];
	$: previews = $profilePreviews[targetId] ?? {};

	$: load(targetId);
	async function load(id: string) {
		const profiles = $profileLists[id] ?? (await loadProfiles(id));
		const missing = profiles.flatMap(({ pages }) => pages.map(({ id }) => id)).filter((profile) => !$profilePreviews[id]?.[profile]);
		if (missing.length) await loadPreviews(id, missing);
	}

	$: list = $profileLists[targetId] ?? [];
	// Profiles that are added by the same draft can be chosen as well.
	$: added = (findDraft($assistant, context.profile)?.draft.profiles ?? []).filter(({ new: isNew, target }) => isNew && !findPage(target, list));
	$: profiles = [
		...groupProfiles(list).flatMap(({ groups }) => groups.flatMap(({ pages }) => pages.map(({ id }) => id))),
		...added.map(({ target }) => target),
	];

	let open: Gesture | null = null;
	$: start(instance.context);
	function start(_: string) {
		open = isPageButton || instance.settings?.profile ? null : "profile";
	}

	function toggle(gesture: Gesture) {
		open = open == gesture ? null : gesture;
	}

	// Steps of a multi action are only ever tapped.
	$: holdable = context.controller == "Keypad" && index == 0;
	$: hold = (holdable && (opened.hold || open == "hold") ? [["hold", $t("profile_switch.hold")]] : []) as [Gesture, string][];
	$: gestures = isPageButton
		? hold
		: context.controller == "Encoder"
			? ([
					["profile", $t("profile_switch.press")],
					["anticlockwise", $t("profile_switch.anticlockwise")],
					["clockwise", $t("profile_switch.clockwise")],
				] satisfies [Gesture, string][])
			: ([["profile", $t("profile_switch.tap")], ...hold] as [Gesture, string][]);

	async function save(changes: Settings) {
		// Changed in place, as the deck keeps its own, newer copy of how the key looks.
		instance.settings = Object.fromEntries(Object.entries({ ...settings, ...changes }).filter(([_, value]) => value != undefined));
		await invoke("set_instance_settings", { context: instance.context, settings: instance.settings });
	}

	function choose(gesture: Gesture, profile: string | undefined) {
		open = null;
		save({ [gesture]: profile });
	}

	function chooseDevice(id: string) {
		// Profiles belong to a device, so the chosen ones do not exist on another.
		save({ device: id == device.id ? undefined : id, profile: undefined, hold: undefined, anticlockwise: undefined, clockwise: undefined });
		open = "profile";
	}
</script>

<div class="flex flex-col gap-2.5 text-neutral-200">
	{#if !isPageButton && (Object.keys(devices).length > 1 || !target)}
		<label class="flex flex-col gap-2 pb-1.5 text-neutral-400">
			{$t("profile_switch.device")}
			<span class="select-wrapper">
				<select
					class="w-full h-11 px-4! text-base! text-neutral-200! border-0! rounded-2xl!"
					value={targetId}
					on:change={(event) => chooseDevice(event.currentTarget.value)}
				>
					{#each Object.values(devices) as { id, name }}
						<option value={id}>{name}</option>
					{/each}
					{#if !target}
						<option value={targetId}>{targetId}</option>
					{/if}
				</select>
			</span>
		</label>
	{/if}

	{#each gestures as [gesture, label] (gesture)}
		{@const wanted = opened[gesture]}
		{@const chosen = wanted && (profiles.includes(wanted) ? wanted : findPage(wanted, list))}
		<div class="bg-neutral-700 rounded-2xl">
			<button class="flex flex-row items-center gap-3 w-full p-2.5 pr-4 text-left" on:click={() => toggle(gesture)} aria-expanded={open == gesture}>
				<span class="shrink-0 min-w-11 pl-1.5 font-semibold text-(--accent)">{label}</span>
				{#if chosen}
					<ProfilePreview device={target ?? device} profile={previews[chosen]} cell={72 / (target ?? device).columns} />
				{/if}
				<span class="grow min-w-0 font-medium leading-tight wrap-anywhere">
					{#if chosen}
						{profileName(chosen, list)}
					{:else if wanted && $profileLists[targetId]}
						<span class="text-yellow-400">{$t("profile_switch.missing")}</span>
					{/if}
				</span>
				<CaretDown size="16" class="shrink-0 text-neutral-400 transition-transform {open == gesture ? 'rotate-180' : ''}" />
			</button>
			{#if open == gesture}
				<div class="grid grid-cols-3 gap-1.5 px-2 pb-2" role="group" aria-label={label}>
					{#each profiles as id (id)}
						<button
							class="flex flex-col items-center gap-1.5 min-w-0 px-1 pt-2 pb-2.5 rounded-xl transition-colors {chosen == id
								? 'bg-(--accent) text-neutral-800'
								: 'hover:bg-neutral-600'}"
							on:click={() => choose(gesture, id)}
							aria-pressed={chosen == id}
						>
							<ProfilePreview device={target ?? device} profile={previews[id]} cell={80 / (target ?? device).columns} />
							<span class="w-full text-center text-xs font-medium leading-tight wrap-anywhere">{profileName(id, list)}</span>
						</button>
					{/each}
				</div>
				{#if gesture == "hold" && opened.hold}
					<div class="px-2 pb-2">
						<button
							class="w-full h-10 font-medium bg-neutral-600 hover:bg-neutral-500 transition-colors rounded-xl"
							on:click={() => choose("hold", heldByDefault && "")}
						>
							{$t("profile_switch.hold.remove")}
						</button>
					</div>
				{/if}
			{/if}
		</div>
	{/each}

	{#if holdable && !hold.length}
		<button
			class="h-12 font-medium text-neutral-300 border-2 border-dashed border-neutral-600 hover:border-neutral-500 transition-colors rounded-2xl"
			on:click={() => toggle("hold")}
		>
			{$t("profile_switch.hold.add")}
		</button>
	{/if}
</div>
