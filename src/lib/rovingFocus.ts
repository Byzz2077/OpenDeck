/**
 * Lets the arrow keys, Home and End move the focus between the items of a list, of which only one can be reached with Tab.
 * Arrows to the sides are only used if there are several columns.
 */
export function moveFocus(event: KeyboardEvent, selector: string, columns: number = 1) {
	const items = [...(event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>(selector)];
	const current = items.indexOf((event.target as HTMLElement).closest<HTMLElement>(selector)!);
	if (current == -1) return;

	const last = items.length - 1;
	const targets: { [key: string]: number } = {
		ArrowUp: current - columns,
		ArrowDown: current + columns,
		Home: 0,
		End: last,
		...(columns > 1 ? { ArrowLeft: current - 1, ArrowRight: current + 1 } : {}),
	};
	if (!(event.key in targets)) return;
	event.preventDefault();
	focusItem(items, Math.max(0, Math.min(last, targets[event.key])));
}

export function focusItem(items: HTMLElement[], index: number) {
	markReachable(items, index);
	items[index]?.focus();
}

/** Makes an item the one that is reached with Tab. */
export function markReachable(items: HTMLElement[], index: number) {
	items.forEach((item, i) => (item.tabIndex = i == index ? 0 : -1));
}
