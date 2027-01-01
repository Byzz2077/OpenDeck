import { type Writable, writable } from "svelte/store";

/** A store that is kept in the browser's storage. `parse` may throw or return null if the stored value can't be used. */
export function persisted<T>(key: string, fallback: T, parse: (stored: string) => T | null = JSON.parse): Writable<T> {
	let initial = fallback;
	try {
		const stored = localStorage.getItem(key);
		if (stored != null) initial = parse(stored) ?? fallback;
	} catch (error) {
		console.warn(`Could not read ${key}`, error);
	}

	const store = writable(initial);
	store.subscribe((value) => {
		try {
			localStorage.setItem(key, JSON.stringify(value));
		} catch (error) {
			console.warn(`Could not save ${key}`, error);
		}
	});
	return store;
}
