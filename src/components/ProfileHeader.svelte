<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";
	import type { ProfileSection } from "$lib/profileNames";

	import Palette from "phosphor-svelte/lib/Palette";

	import { t } from "$lib/i18n";
	import { automaticColour, chooseColour, chosenColours, PROFILE_COLOURS, type ProfileColour } from "$lib/profileColours";
	import { findProfileIcons } from "$lib/profileIcons";
	import { displayName } from "$lib/profileNames";
	import { profilePreviews } from "$lib/profilePreviews";
	import { profileManager } from "$lib/singletons";

	export let device: DeviceInfo;
	export let profile: Profile;
	export let sections: ProfileSection[];
	export let colour: ProfileColour | undefined = undefined;

	let choosing = false;

	$: groups = sections.flatMap((section) => section.groups);
	$: index = groups.findIndex(({ pages }) => pages.some(({ id }) => id == profile.id));
	$: group = groups[index];

	// Pages of one set share the colour of the first page.
	$: colourKey = group?.pages[0].id ?? profile.id;
	$: icons = findProfileIcons($profilePreviews[device.id]);
	$: icon = group?.pages.map(({ id }) => icons[id]).find((image) => image);

	let automatic = "violet";
	let request = 0;
	$: updateAutomatic(colourKey, icon, index);
	async function updateAutomatic(key: string, icon: string | undefined, index: number) {
		const current = ++request;
		const name = await automaticColour(key, icon, Math.max(index - 1, 0));
		if (current == request) automatic = name;
	}

	$: colourName = $chosenColours[device.id]?.[colourKey] ?? automatic;
	$: colour = PROFILE_COLOURS[colourName] ?? PROFILE_COLOURS.violet;
</script>

<div class="flex flex-row flex-wrap items-center gap-x-4 gap-y-2 min-h-12 pl-3">
	<h1 class="min-w-0 truncate font-bold text-4xl tracking-tight text-neutral-200">{group?.name ?? displayName(profile.id)}</h1>

	{#if group && group.pages.length > 1}
		<div class="flex flex-row gap-1.5" role="group">
			{#each group.pages as { id, label, number } (id)}
				<button
					class="w-10 h-10 font-bold rounded-full transition-colors {id == profile.id
						? 'bg-(--accent) text-neutral-800'
						: 'bg-black/35 hover:bg-black/50 text-neutral-200'}"
					on:click={() => $profileManager?.setProfile(id)}
					title={id}
					aria-label={label}
					aria-pressed={id == profile.id}
				>
					{number}
				</button>
			{/each}
		</div>
	{/if}

	<div class="flex flex-row items-center gap-2">
		<button
			class="flex justify-center items-center w-10 h-10 text-neutral-200 bg-black/35 hover:bg-black/50 transition-colors rounded-full"
			on:click={() => (choosing = !choosing)}
			title={$t("profile_colour.choose")}
			aria-label={$t("profile_colour.choose")}
			aria-expanded={choosing}
		>
			<Palette size="20" />
		</button>
		{#if choosing}
			{#each Object.entries(PROFILE_COLOURS) as [name, { accent }], i (name)}
				<button
					class="w-7 h-7 rounded-full transition-transform hover:scale-110"
					class:ring-2={name == colourName}
					class:ring-offset-2={name == colourName}
					class:ring-white={name == colourName}
					class:ring-offset-(--stage)={name == colourName}
					style:background={accent}
					on:click={() => {
						chooseColour(device.id, colourKey, name);
						choosing = false;
					}}
					aria-label={$t("profile_colour.n", { n: i + 1 })}
					aria-pressed={name == colourName}
				></button>
			{/each}
		{/if}
	</div>
</div>
