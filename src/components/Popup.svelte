<script lang="ts" context="module">
	// Popups can be stacked. Only the one on top reacts to the Escape key.
	const open: symbol[] = [];
</script>

<script lang="ts">
	import X from "phosphor-svelte/lib/X";

	import { t } from "$lib/i18n";
	import { portal } from "$lib/portal";

	import { createEventDispatcher, onDestroy, tick } from "svelte";

	export let show = false;
	export let title = "";
	export let label = title;
	export let width = "44rem";

	const dispatch = createEventDispatcher<{ close: void }>();
	const id = Symbol();

	let popupEl: HTMLDivElement;
	let previousFocus: HTMLElement | null = null;

	function release() {
		const index = open.indexOf(id);
		if (index != -1) open.splice(index, 1);
		previousFocus?.focus({ preventScroll: true });
		previousFocus = null;
	}

	$: if (show) {
		if (!open.includes(id)) {
			open.push(id);
			previousFocus = document.activeElement as HTMLElement | null;
			tick().then(() => popupEl?.focus());
		}
	} else if (open.includes(id)) {
		release();
	}

	onDestroy(release);
</script>

<svelte:window
	on:keydown={(event) => {
		if (event.key != "Escape" || event.defaultPrevented || open.at(-1) != id) return;
		event.preventDefault();
		dispatch("close");
	}}
/>

{#if show}
	<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
	<div
		class="popup-backdrop fixed inset-0 z-30 flex justify-center items-center p-6 bg-black/60"
		use:portal={"#popups"}
		on:click|self={() => dispatch("close")}
	>
		<div
			bind:this={popupEl}
			class="popup flex flex-col w-full max-h-full overflow-hidden text-neutral-200 bg-neutral-900 rounded-3xl shadow-2xl outline-none"
			style:max-width={width}
			role="dialog"
			aria-modal="true"
			tabindex="-1"
			aria-label={label}
		>
			<div class="flex flex-row shrink-0 items-start gap-4 p-5 pb-4">
				<div class="grow min-w-0">
					<slot name="header"><h2 class="py-1.5 font-bold text-2xl leading-tight">{title}</h2></slot>
				</div>
				<button
					class="flex shrink-0 justify-center items-center w-11 h-11 bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-xl"
					on:click={() => dispatch("close")}
					title={$t("settings.close")}
					aria-label={$t("settings.close")}
				>
					<X size="20" />
				</button>
			</div>
			<div class="grow min-h-0 px-5 pb-5 overflow-auto">
				<slot />
			</div>
			{#if $$slots.footer}
				<div class="shrink-0 px-5 py-4 bg-black/20">
					<slot name="footer" />
				</div>
			{/if}
		</div>
	</div>
{/if}

<style>
	.popup-backdrop {
		animation: fade 0.16s ease-out;
	}

	.popup {
		animation: rise 0.18s ease-out;
	}

	@keyframes fade {
		from {
			opacity: 0;
		}
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(12px) scale(0.97);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.popup-backdrop,
		.popup {
			animation: none;
		}
	}
</style>
