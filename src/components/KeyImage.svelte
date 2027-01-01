<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";

	import { CanvasLock, clearCanvas, renderImage } from "$lib/rendererHelper";

	/** Shows what a key looks like, without being connected to a device. */
	export let instance: ActionInstance | null;
	/** The state to show, if it is not the current one. */
	export let index: number | undefined = undefined;
	export let wide: boolean = false;

	let canvas: HTMLCanvasElement;
	const lock = new CanvasLock();
	$: if (canvas) render(instance, index ?? instance?.current_state ?? 0);
	async function render(instance: ActionInstance | null, index: number) {
		const unlock = await lock.lock();
		try {
			const state = instance?.states[index];
			if (instance && state) await renderImage(canvas, state, instance.action.states[index]?.image ?? instance.action.icon);
			else clearCanvas(canvas);
		} finally {
			unlock();
		}
	}
</script>

{#if wide}
	<canvas bind:this={canvas} class="block w-full h-full" width={496} height={116} aria-hidden="true" />
{:else}
	<canvas bind:this={canvas} class="block w-full h-full" width={240} height={240} aria-hidden="true" />
{/if}
