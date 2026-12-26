<script lang="ts">
	import Check from "phosphor-svelte/lib/Check";
	import WarningCircle from "phosphor-svelte/lib/WarningCircle";

	import { t } from "$lib/i18n";

	export let icon: string;
	export let name: string;
	export let detail: string;
	export let description: string | undefined = undefined;
	export let installed: boolean = false;
	export let disconnected: boolean = false;
	export let update: string | false | undefined = undefined;
</script>

<button
	class="flex flex-row items-center gap-3.5 min-w-0 p-3 text-left bg-neutral-900 hover:bg-neutral-700 rounded-3xl transition hover:-translate-y-0.5 active:scale-[0.98]"
	on:click
	title={name}
>
	<img src={icon} class="shrink-0 w-16 h-16 object-cover bg-key rounded-2xl" class:opacity-60={disconnected} alt="" loading="lazy" />
	<span class="flex flex-col grow min-w-0">
		<span class="font-semibold leading-tight text-neutral-200 line-clamp-2">{name}</span>
		<span class="text-sm truncate text-neutral-400">{detail}</span>
		{#if description}
			<span class="text-sm leading-snug text-neutral-400 line-clamp-1">{description}</span>
		{/if}
	</span>
	{#if disconnected}
		<WarningCircle size="22" class="shrink-0 text-yellow-500" />
	{:else if update}
		<span class="shrink-0 px-2.5 py-1 text-sm font-semibold whitespace-nowrap text-neutral-800 bg-amber-300 rounded-full">{$t("plugin_manager.update")}</span>
	{:else if installed}
		<span class="flex shrink-0 justify-center items-center w-8 h-8 text-green-300 bg-green-300/15 rounded-full"><Check size="16" weight="bold" /></span>
	{/if}
</button>
