/** Svelte action that renders an element inside another container, while its component stays where it is. */
export function portal(node: HTMLElement, target: string) {
	document.querySelector(target)?.appendChild(node);
	return {
		destroy() {
			node.remove();
		},
	};
}
