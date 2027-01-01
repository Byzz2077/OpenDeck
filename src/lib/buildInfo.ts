import { invoke } from "@tauri-apps/api/core";
import { derived, readable } from "svelte/store";

/** Version, target and dependencies of the app, as HTML. Empty until it was loaded. */
export const buildInfo = readable("", (set) => {
	invoke<string>("get_build_info").then(set);
});

/** The first line contains the target that the app was built for, such as "x86_64-unknown-linux-gnu". */
const target = derived(buildInfo, ($buildInfo) => $buildInfo.split("</summary>")[0]);

export const isLinux = derived(target, ($target) => $target.includes("linux"));
export const isMac = derived(target, ($target) => $target.includes("darwin"));
export const isWindows = derived(target, ($target) => $target.includes("windows"));
