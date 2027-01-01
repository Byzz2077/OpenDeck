import { fetchNative } from "./github.ts";

import DOMPurify from "dompurify";
import { Marked } from "marked";
import markedAlert from "marked-alert";
import { baseUrl } from "marked-base-url";

/** Renders Markdown from anywhere. Relative links start at `base`. */
export async function renderMarkdown(markdown: string, base?: string): Promise<string> {
	const marked = new Marked(markedAlert());
	if (base) marked.use(baseUrl(base));
	// The result has to be cleaned and not the source, as Markdown can contain code that only looks like HTML.
	return DOMPurify.sanitize(await marked.parse(markdown));
}

/** The README of a repository as HTML, or null if there is none. */
export async function loadReadme(repository: string): Promise<string | null> {
	for (const path of ["main/README.md", "main/readme.md", "master/README.md", "master/readme.md"]) {
		const url = `https://raw.githubusercontent.com/${repository}/${path}`;
		const response = await fetchNative(url);
		if (response.ok) return renderMarkdown(await response.text(), url);
	}
	return null;
}
