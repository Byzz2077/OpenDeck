<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { getImage } from "$lib/rendererHelper";

	export let device: DeviceInfo;
	export let profile: Profile | undefined;
	/** Size of a key in pixels, including the gap next to it. */
	export let cell: number = 18;
	/** Leaves out the body of the deck. */
	export let plain: boolean = false;

	$: images = Array.from({ length: device.rows * device.columns }, (_, i) => {
		const instance = profile?.keys[i];
		const state = instance?.states[instance.current_state];
		return instance && state ? getImage(state.image_override ?? state.image, instance.action.icon) : null;
	});
</script>

<span
	class="grid shrink-0 {plain ? '' : 'bg-deck'}"
	style:grid-template-columns="repeat({device.columns}, 1fr)"
	style:gap="{cell / 6}px"
	style:padding="{cell / 3}px"
	style:border-radius="{cell * 0.62}px"
	style:width="{device.columns * cell + cell / 2}px"
	aria-hidden="true"
>
	{#each images as image}
		<span class="block aspect-square overflow-hidden bg-key" style:border-radius="{cell / 4.5}px">
			{#if image}
				<img
					src={image}
					alt=""
					draggable="false"
					class="w-full h-full object-cover"
					on:error={(event) => event.currentTarget instanceof HTMLElement && (event.currentTarget.style.display = "none")}
				/>
			{/if}
		</span>
	{/each}
</span>
