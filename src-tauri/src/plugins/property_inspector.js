// Runs in every property inspector, next to property_inspector.css. Nothing here is specific to a plugin.
(() => {
	const root = document.documentElement;

	const componentStyle = new CSSStyleSheet();
	componentStyle.replaceSync(document.getElementById("opendeck_component_style").textContent);

	// Only restyle pages that already have a dark background, as text would become unreadable on others.
	function updateTheme() {
		root.classList.remove("opendeck_theme");
		// Drawing the colour converts any format, such as oklch, to RGB. Transparent colours are drawn as black.
		const context = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d");
		context.fillStyle = getComputedStyle(document.body).backgroundColor;
		context.fillRect(0, 0, 1, 1);
		const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
		const dark = 0.3 * r + 0.6 * g + 0.1 * b < 80;
		root.classList.toggle("opendeck_theme", dark);
		componentStyle.disabled = !dark;
	}

	// Web components can contain others, and draw their content later on.
	function updateComponents(parent) {
		for (const { shadowRoot } of parent.querySelectorAll("*")) {
			if (!shadowRoot) continue;
			if (!shadowRoot.adoptedStyleSheets.includes(componentStyle)) {
				shadowRoot.adoptedStyleSheets = [...shadowRoot.adoptedStyleSheets, componentStyle];
				observer.observe(shadowRoot, { childList: true, subtree: true });
			}
			updateComponents(shadowRoot);
		}
	}

	// Controls that a page draws itself are usually hidden or have a style of their own, so leave those alone.
	function updateControls() {
		updateComponents(document);
		for (const checkbox of document.querySelectorAll('input[type="checkbox"]:not(.opendeck_switch)')) {
			const style = getComputedStyle(checkbox);
			if (style.display != "none" && style.opacity != "0" && style.appearance == "auto") checkbox.classList.add("opendeck_switch");
		}
		for (const select of document.querySelectorAll("select:not(.opendeck_select)")) {
			if (select.closest(".sdpi-item") || getComputedStyle(select).appearance != "none") select.classList.add("opendeck_select");
		}
	}

	const observer = new MutationObserver(updateControls);
	observer.observe(document.body, { childList: true, subtree: true });
	updateTheme();
	updateControls();
	window.addEventListener("load", () => {
		updateTheme();
		updateControls();
	});

	// The browser's dropdown for <datalist> hides every option that does not match the current value, and is not limited to the
	// panel. Replace it with one that shows all options until the user types.
	let input = null;
	let list = null;

	function close() {
		list?.remove();
		list = input = null;
	}

	function choose(value) {
		const target = input;
		close();
		target.value = value;
		target.dispatchEvent(new Event("input", { bubbles: true }));
		target.dispatchEvent(new Event("change", { bubbles: true }));
	}

	function open(target, filter) {
		const options = [...(document.getElementById(target.dataset.opendeckList)?.options ?? [])];
		const matching = options.filter((option) => `${option.value} ${option.label}`.toLowerCase().includes(filter.toLowerCase()));
		close();
		if (!matching.length) return;

		input = target;
		list = Object.assign(document.createElement("div"), { className: "opendeck_suggestions" });
		for (const option of matching) {
			const item = Object.assign(document.createElement("div"), { textContent: option.label || option.value });
			item.classList.toggle("active", option.value == target.value);
			// Not a click, as the input would lose focus first.
			item.addEventListener("mousedown", (event) => {
				event.preventDefault();
				choose(option.value);
			});
			list.append(item);
		}
		const rect = target.getBoundingClientRect();
		Object.assign(list.style, { left: `${rect.left}px`, top: `${rect.bottom + 5}px`, width: `${rect.width}px` });
		document.body.append(list);
		list.querySelector(".active")?.scrollIntoView({ block: "nearest" });
	}

	document.addEventListener("focusin", ({ target }) => {
		if (!(target instanceof HTMLInputElement)) return;
		const id = target.getAttribute("list");
		if (id) {
			target.dataset.opendeckList = id;
			target.removeAttribute("list");
		}
		if (target.dataset.opendeckList) open(target, "");
	});
	document.addEventListener("focusout", close);
	document.addEventListener("scroll", ({ target }) => target != list && close(), true);
	document.addEventListener("input", ({ target, isTrusted }) => {
		if (isTrusted && target.dataset?.opendeckList) open(target, target.value);
	});
	document.addEventListener(
		"keydown",
		(event) => {
			if (!list) return;
			const items = [...list.children];
			const index = items.findIndex((item) => item.classList.contains("active"));
			if (event.key == "ArrowDown" || event.key == "ArrowUp") {
				const next = items[Math.min(Math.max(index + (event.key == "ArrowDown" ? 1 : -1), 0), items.length - 1)];
				items[index]?.classList.remove("active");
				next.classList.add("active");
				next.scrollIntoView({ block: "nearest" });
			} else if (event.key == "Enter" && index != -1) {
				items[index].dispatchEvent(new MouseEvent("mousedown", { cancelable: true }));
			} else if (event.key == "Escape") {
				close();
			} else {
				return;
			}
			event.preventDefault();
			event.stopPropagation();
		},
		true,
	);
})();
