import { listen } from "@tauri-apps/api/event";
import { onDestroy } from "svelte";

/** Handles an event of the backend until the component is destroyed. Has to be called while the component is created. */
export function listenWhileMounted<T>(event: string, handler: (payload: T) => void) {
	const listening = listen<T>(event, ({ payload }) => handler(payload));
	onDestroy(() => listening.then((stop) => stop()));
}
