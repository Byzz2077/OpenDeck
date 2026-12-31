<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";

	import { CanvasLock, clearCanvas, renderImage } from "$lib/rendererHelper";

	/** Shows what a key looks like, without being connected to a device. */
	export let instance: ActionInstance | null;
	export let wide: boolean = false;

	let canvas: HTMLCanvasElement;
	const lock = new CanvasLock();
	$: if (canvas) render(instance);
	async function render(instance: ActionInstance | null) {
		const unlock = await lock.lock();
		try {
			const index = instance?.current_state ?? 0;
			const state = instance?.states[index];
			if (instance && state) {
				await renderImage(canvas, null, state, instance.action.states[index]?.image ?? instance.action.icon, false, false, true, false, false, 0);
			} else {
				clearCanvas(canvas);
			}
		} finally {
			unlock();
		}
	}
</script>

{#if wide}
	<canvas bind:this={canvas} class="block w-full h-full" width={496} height={116} aria-hidden="true" />
{:else}
	<canvas bind:this={canvas} class="block w-full h-full" width={192} height={192} aria-hidden="true" />
{/if}
