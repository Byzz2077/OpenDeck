/// <reference lib="deno.ns" />

import assert from "node:assert/strict";
import { chooseRelease, detailsFromManifest, differentVersion, installableAssets, newerVersion } from "../src/lib/pluginUpdates.ts";

const plugin = { name: "Example", author: "Someone", version: "1.2.0", url: "https://github.com/someone/example", builtin: false };
const release = (tag_name: string, ...names: string[]) => ({ tag_name, assets: names.map((name) => ({ name })) });

Deno.test("Repositories are found in the links of manifests", () => {
	const repository = (url: string | null | undefined) => detailsFromManifest({ ...plugin, url })?.repository;
	const expected = "https://github.com/someone/example.plugin";
	for (const end of ["", "/", ".git", "/releases/latest", "#readme", "?tab=readme"]) assert.equal(repository(expected + end), expected);
	for (const url of [
		null,
		undefined,
		"",
		"https://example.com",
		"https://github.com/someone",
		"http://github.com/someone/example",
		"https://github.com.example.com/someone/example",
		"https://example.com/https://github.com/someone/example",
	]) {
		assert.equal(repository(url), undefined);
	}
});

Deno.test("Plugins that come with the app are not updated on their own", () => {
	assert.equal(detailsFromManifest({ ...plugin, builtin: true }), undefined);
});

Deno.test("Only newer versions are updates", () => {
	const update = (installed: string, tag: string) => newerVersion(release(tag, "example.streamDeckPlugin"), { ...plugin, version: installed });
	assert.equal(update("1.2.0", "v1.2.1"), "1.2.1");
	assert.equal(update("1.9.0", "1.10.0"), "1.10.0");
	assert.equal(update("1.2.0.0", "v2"), "2");
	for (const [installed, tag] of [
		["1.2.0", "v1.2.0"],
		["1.2.0.0", "v1.2"],
		["1.2.0", "v1.1.9"],
		["1.2.0", "nightly"],
		["1.2.0", "v2.0.0-beta"],
		["unknown", "v2.0.0"],
	]) {
		assert.equal(update(installed, tag), false);
	}
});

Deno.test("Releases without a file of a plugin are not updates", () => {
	assert.equal(newerVersion(release("v2.0.0"), plugin), false);
	assert.equal(newerVersion(release("v2.0.0", "source.zip"), plugin), false);
	assert.equal(newerVersion({ tag_name: "v2.0.0" }, plugin), false);
});

Deno.test("Test versions are only installed if there is nothing else", () => {
	const stable = { tag_name: "v1.0", prerelease: false, assets: [] };
	const beta = { tag_name: "v1.1-beta", prerelease: true, assets: [] };
	assert.equal(chooseRelease([beta, stable]), stable);
	assert.equal(chooseRelease([beta]), beta);
	assert.equal(chooseRelease([]), undefined);
});

Deno.test("Only plugins are offered from the files of a release", () => {
	const names = ["plugin.streamDeckPlugin", "plugin.zip", "plugin.zip.sha256", "source.tar.gz"];
	const assets = names.map((name) => ({ name, browser_download_url: "", download_count: 0 }));
	assert.deepEqual(
		installableAssets({ tag_name: "v1.0", prerelease: false, assets }).map(({ name }) => name),
		["plugin.streamDeckPlugin", "plugin.zip"],
	);
});

Deno.test("The same version can be written in different ways", () => {
	assert.equal(differentVersion({ tag_name: "v1.2.3" }, { version: "1.2.3.0" }), false);
	assert.equal(differentVersion({ tag_name: "v1.2.4" }, { version: "1.2.3" }), "1.2.4");
});
