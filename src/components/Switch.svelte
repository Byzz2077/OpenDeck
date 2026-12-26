<script lang="ts">
	import { createEventDispatcher } from "svelte";

	export let label: string;
	export let description: string = "";
	export let checked: boolean;

	const dispatch = createEventDispatcher<{ change: boolean }>();

	function toggle() {
		checked = !checked;
		dispatch("change", checked);
	}
</script>

<button class="flex flex-row items-center gap-6 w-full py-3 text-left" role="switch" aria-checked={checked} on:click={toggle}>
	<span class="grow min-w-0">
		<span class="block font-medium text-neutral-200">{label}</span>
		{#if description}
			<span class="block text-sm leading-snug text-neutral-400">{description}</span>
		{/if}
	</span>
	<span class="shrink-0 w-12 h-7 p-1 rounded-full transition-colors {checked ? 'bg-(--accent)' : 'bg-neutral-600'}" aria-hidden="true">
		<span class="block w-5 h-5 rounded-full transition-transform {checked ? 'translate-x-5 bg-neutral-800' : 'bg-neutral-300'}"></span>
	</span>
</button>
