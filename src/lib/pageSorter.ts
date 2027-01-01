import { get, writable } from "svelte/store";

/**
 * Sorts pages by dragging them, or with the arrow keys. The list needs `position: relative`, and its items need `data-page`.
 *
 * The order that is shown belongs to the caller while nothing is dragged.
 */
export function createPageSorter(save: (order: string[]) => Promise<unknown>) {
	const order = writable<string[]>([]);
	const dragged = writable<string | null>(null);
	let list: HTMLElement;
	let start: { id: string; x: number; y: number } | null = null;
	/** Letting go of a page that was dragged also counts as a click. */
	let ignoreClick = false;

	function move(id: string, index: number) {
		const rest = get(order).filter((other) => other != id);
		order.set([...rest.slice(0, index), id, ...rest.slice(index)]);
	}

	const itemOf = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>("[data-page]") : null);

	function press(event: PointerEvent) {
		// Fields and smaller buttons on a page are not for dragging it.
		const handle = event.target instanceof Element ? event.target.closest("[data-drag]") : null;
		const id = handle && itemOf(handle)?.dataset.page;
		if (id && !event.button && !get(dragged) && get(order).length > 1) start = { id, x: event.clientX, y: event.clientY };
	}

	function drag(event: PointerEvent) {
		if (!start || (!get(dragged) && Math.hypot(event.clientX - start.x, event.clientY - start.y) < 6)) return;
		dragged.set(start.id);
		const { left, top } = list.getBoundingClientRect();
		let nearest = start.id;
		let smallest = Infinity;
		for (const item of list.querySelectorAll<HTMLElement>("[data-page]")) {
			// These do not change while a page slides to its place.
			const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = item;
			const distance = Math.hypot(event.clientX - left - offsetLeft - offsetWidth / 2, event.clientY - top - offsetTop - offsetHeight / 2);
			if (distance < smallest) [nearest, smallest] = [item.dataset.page!, distance];
		}
		if (nearest != start.id) move(start.id, get(order).indexOf(nearest));
	}

	async function drop() {
		if (!start) return;
		start = null;
		if (!get(dragged)) return;
		ignoreClick = true;
		setTimeout(() => (ignoreClick = false));
		await save(get(order));
		dragged.set(null);
	}

	function cancel() {
		start = null;
		dragged.set(null);
	}

	function keydown(event: KeyboardEvent) {
		const id = (event.target as Element).closest("[data-drag]") && itemOf(event.target)?.dataset.page;
		const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		if (!id || !step) return;
		const index = get(order).indexOf(id) + step;
		if (!get(order)[index]) return;
		event.preventDefault();
		move(id, index);
		save(get(order));
	}

	function click(event: MouseEvent) {
		if (ignoreClick) event.stopPropagation();
	}

	// The browser would drag a picture or a selection instead.
	const dragstart = (event: DragEvent) => event.preventDefault();

	/** Svelte action for the element that contains the pages. */
	function sortable(node: HTMLElement) {
		list = node;
		node.addEventListener("pointerdown", press);
		node.addEventListener("keydown", keydown);
		node.addEventListener("dragstart", dragstart);
		node.addEventListener("click", click, true);
		window.addEventListener("pointermove", drag);
		window.addEventListener("pointerup", drop);
		window.addEventListener("pointercancel", cancel);
		return {
			destroy() {
				window.removeEventListener("pointermove", drag);
				window.removeEventListener("pointerup", drop);
				window.removeEventListener("pointercancel", cancel);
			},
		};
	}

	return { order, dragged, sortable };
}
