<script lang="ts" context="module">
	export const MIN_SCALE = 10;
	export const MAX_SCALE = 400;
</script>

<script lang="ts">
	import type { ActionState } from "$lib/ActionState";

	import { t } from "$lib/i18n";
	import { getImage } from "$lib/rendererHelper";

	import { createEventDispatcher } from "svelte";

	export let state: ActionState;
	export let fallback: string;
	/** Whether the picture is for a display that is much wider than it is high. */
	export let wide: boolean = false;

	type Position = Pick<ActionState, "image_scale" | "image_x" | "image_y">;
	const dispatch = createEventDispatcher<{ move: Position; done: void }>();

	/** How close to the centre a picture has to be to jump there, in percent of the frame. */
	const SNAP = 3;

	$: width = wide ? 248 : 144;
	$: height = wide ? 58 : 144;
	$: scale = state.image_scale || 100;
	$: source = getImage(state.image_override ?? state.image, fallback);

	/** Some of the picture always stays in the frame, so that it can be moved back. */
	function limit(offset: number, scale: number): number {
		const most = 50 + scale / 2 - Math.min(15, scale / 2);
		return Math.round(Math.max(-most, Math.min(most, offset)) * 10) / 10;
	}

	function change(changes: Partial<Position>) {
		const next = { image_scale: scale, image_x: state.image_x, image_y: state.image_y, ...changes };
		next.image_scale = Math.round(Math.max(MIN_SCALE, Math.min(MAX_SCALE, next.image_scale)));
		dispatch("move", { ...next, image_x: limit(next.image_x, next.image_scale), image_y: limit(next.image_y, next.image_scale) });
	}

	/** Changes the size around the centre of the frame, so what is in the middle stays there. */
	function zoom(to: number) {
		const next = Math.max(MIN_SCALE, Math.min(MAX_SCALE, to));
		change({ image_scale: next, image_x: (state.image_x * next) / scale, image_y: (state.image_y * next) / scale });
	}

	let start: { x: number; y: number; image_x: number; image_y: number } | null = null;
	const snap = (offset: number) => (Math.abs(offset) < SNAP ? 0 : offset);

	function drag(event: PointerEvent) {
		if (!start) return;
		change({
			image_x: snap(start.image_x + ((event.clientX - start.x) / width) * 100),
			image_y: snap(start.image_y + ((event.clientY - start.y) / height) * 100),
		});
	}

	function finish() {
		if (start && (start.image_x != state.image_x || start.image_y != state.image_y)) dispatch("done");
		start = null;
	}

	let settling: ReturnType<typeof setTimeout> | undefined;
	/** Scrolling and typing have no clear end. */
	function finishSoon() {
		clearTimeout(settling);
		settling = setTimeout(() => dispatch("done"), 300);
	}

	function handleKeydown(event: KeyboardEvent) {
		const step = event.shiftKey ? 10 : 1;
		const [x, y] = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[event.key] ?? [0, 0];
		if (x || y) change({ image_x: state.image_x + x, image_y: state.image_y + y });
		else if (event.key == "+") zoom(scale * 1.1);
		else if (event.key == "-") zoom(scale / 1.1);
		else return;
		event.preventDefault();
		finishSoon();
	}

	$: moved = scale != 100 || state.image_x != 0 || state.image_y != 0;
</script>

<div class="flex flex-col shrink-0 gap-3">
	<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
	<div
		class="relative overflow-hidden bg-key rounded-2xl touch-none select-none {start ? 'cursor-grabbing' : 'cursor-grab'} {wide ? 'h-32' : 'h-52'}"
		role="application"
		tabindex="0"
		aria-label={$t("instance_editor.image.frame")}
		on:pointerdown={(event) => {
			if (event.button) return;
			event.currentTarget.setPointerCapture(event.pointerId);
			start = { x: event.clientX, y: event.clientY, image_x: state.image_x, image_y: state.image_y };
		}}
		on:pointermove={drag}
		on:pointerup={finish}
		on:pointercancel={finish}
		on:wheel|nonpassive|preventDefault={(event) => {
			zoom(scale * Math.exp(-Math.sign(event.deltaY) * 0.08));
			finishSoon();
		}}
		on:keydown={handleKeydown}
	>
		<div class="absolute left-1/2 top-1/2 -translate-1/2" style:width="{width}px" style:height="{height}px" style:background={state.background_colour}>
			<img
				src={source}
				alt=""
				draggable="false"
				class="absolute max-w-none"
				style:width="{scale}%"
				style:height="{scale}%"
				style:left="{50 - scale / 2 + state.image_x}%"
				style:top="{50 - scale / 2 + state.image_y}%"
			/>
			<!-- What is outside of the key stays visible, but dark. -->
			<div class="absolute inset-0 {wide ? 'rounded-xl' : 'rounded-[1.75rem]'} frame"></div>
		</div>
	</div>

	<div class="flex flex-row items-center gap-3">
		<!-- Each step changes the size by the same factor. -->
		<input
			type="range"
			min={Math.log(MIN_SCALE)}
			max={Math.log(MAX_SCALE)}
			step="0.01"
			value={Math.log(scale)}
			on:input={(event) => zoom(Math.exp(event.currentTarget.valueAsNumber))}
			on:change={() => dispatch("done")}
			class="grow min-w-0"
			aria-label={$t("instance_editor.image.scale")}
			aria-valuetext="{scale}%"
		/>
		<span class="w-12 text-right font-medium tabular-nums">{scale}%</span>
		<button
			class="h-8 px-3.5 text-sm font-semibold bg-neutral-700 hover:bg-neutral-600 transition-colors rounded-full"
			class:invisible={!moved}
			on:click={() => {
				change({ image_scale: 100, image_x: 0, image_y: 0 });
				dispatch("done");
			}}
		>
			{$t("instance_editor.image.reset")}
		</button>
	</div>
</div>

<style>
	.frame {
		box-shadow:
			0 0 0 2px var(--accent),
			0 0 0 999px rgb(17 16 19 / 0.72);
	}
</style>
