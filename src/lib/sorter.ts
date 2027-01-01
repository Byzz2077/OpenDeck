import { get, writable } from "svelte/store";

/**
 * Sorts a list by dragging its items, or with the arrow keys. The list needs `position: relative`, its items need `data-item` with their ID, and whatever
 * they are dragged by needs `data-drag`.
 *
 * The order that is shown belongs to the caller while nothing is dragged.
 */
export function createSorter(save: (order: string[]) => Promise<unknown>) {
	const order = writable<string[]>([]);
	const dragged = writable<string | null>(null);
	let list: HTMLElement;
	let start: { id: string; x: number; y: number } | null = null;
	/** Letting go of an item that was dragged also counts as a click. */
	let ignoreClick = false;

	function move(id: string, index: number) {
		const rest = get(order).filter((other) => other != id);
		order.set([...rest.slice(0, index), id, ...rest.slice(index)]);
	}

	const itemOf = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>("[data-item]") : null);

	function press(event: PointerEvent) {
		// Fields and smaller buttons on an item are not for dragging it.
		const handle = event.target instanceof Element ? event.target.closest("[data-drag]") : null;
		const id = handle && itemOf(handle)?.dataset.item;
		if (id && !event.button && !get(dragged) && get(order).length > 1) start = { id, x: event.clientX, y: event.clientY };
	}

	function drag(event: PointerEvent) {
		if (!start || (!get(dragged) && Math.hypot(event.clientX - start.x, event.clientY - start.y) < 6)) return;
		dragged.set(start.id);
		const bounds = list.getBoundingClientRect();
		const x = event.clientX - bounds.left;
		const y = event.clientY - bounds.top;
		// The offsets do not change while an item slides to its place.
		const items = [...list.querySelectorAll<HTMLElement>("[data-item]")].map(({ dataset, offsetLeft, offsetTop, offsetWidth, offsetHeight }) => ({
			id: dataset.item!,
			left: offsetLeft,
			right: offsetLeft + offsetWidth,
			width: offsetWidth,
			distance: Math.hypot(x - offsetLeft - offsetWidth / 2, y - offsetTop - offsetHeight / 2),
		}));
		const nearest = items.reduce((a, b) => (b.distance < a.distance ? b : a));
		if (nearest.id == start.id) return;
		const from = get(order).indexOf(start.id);
		const to = get(order).indexOf(nearest.id);
		// A narrow item would jump back and forth over a wider one if it did not end up below the pointer.
		const { width } = items.find(({ id }) => id == start!.id)!;
		if (from < to ? x > nearest.left && x < nearest.right - width : x < nearest.right && x > nearest.left + width) return;
		move(start.id, to);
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
		const id = (event.target as Element).closest("[data-drag]") && itemOf(event.target)?.dataset.item;
		const step = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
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

	/** Svelte action for the element that contains the items. */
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
