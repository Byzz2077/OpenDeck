<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { getImage } from "$lib/rendererHelper";

	export let device: DeviceInfo;
	export let profile: Profile | undefined;

	$: images = Array.from({ length: device.rows * device.columns }, (_, i) => {
		const instance = profile?.keys[i];
		const state = instance?.states[instance.current_state];
		return instance && state ? getImage(state.image_override ?? state.image, instance.action.icon) : null;
	});
</script>

<span
	class="grid shrink-0 gap-[3px] p-1.5 bg-deck rounded-xl"
	style:grid-template-columns="repeat({device.columns}, 1fr)"
	style:width="{Math.min(device.columns, 8) * 18 + 12}px"
	aria-hidden="true"
>
	{#each images as image}
		<span class="block aspect-square overflow-hidden bg-key rounded-[4px]">
			{#if image}
				<img
					src={image}
					alt=""
					class="w-full h-full object-cover"
					on:error={(event) => event.currentTarget instanceof HTMLElement && (event.currentTarget.style.display = "none")}
				/>
			{/if}
		</span>
	{/each}
</span>
