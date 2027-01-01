<script lang="ts">
	import Trash from "phosphor-svelte/lib/Trash";

	import { t } from "$lib/i18n";

	import { createEventDispatcher } from "svelte";

	/** What is deleted. */
	export let label: string;
	export let disabled: boolean = false;
	/** Whether it was clicked once, and waits for the second click. */
	export let armed: boolean = false;
	let className: string = "";
	export { className as class };

	const dispatch = createEventDispatcher<{ delete: void }>();
</script>

<button
	class="shrink-0 grid place-items-center min-w-8 h-8 text-sm font-semibold rounded-full transition-colors disabled:opacity-30 {armed
		? 'px-3 bg-red-500 text-white opacity-100!'
		: className}"
	{disabled}
	on:click|stopPropagation={() => {
		if (armed) dispatch("delete");
		armed = !armed;
	}}
	on:pointerleave={() => (armed = false)}
	on:blur={() => (armed = false)}
	title={label}
	aria-label={armed ? `${$t("delete.confirm")} ${label}` : label}
>
	{#if armed}
		{$t("delete.confirm")}
	{:else}
		<Trash size="16" weight="bold" />
	{/if}
</button>
