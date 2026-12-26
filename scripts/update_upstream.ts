/// <reference lib="deno.ns" />

// Brings in new releases of the original project. Run by .github/workflows/update-upstream.yml, in two steps:
//
//   prepare  Merges the latest release into a candidate branch, which is then built and tested by the workflow.
//   report   Opens a pull request with the result, or updates the one that is still open.
//
// There is at most one pull request at a time. It only moves on to a newer release once that has been merged and tested, and
// is commented on otherwise. Each release is only reported once, and nothing is ever merged into the main branch.

const UPSTREAM = "nekename/OpenDeck";
const MAIN = "main";
const BRANCH = "update-upstream";
const CANDIDATE = "update-upstream-candidate";
const NEEDS_ATTENTION = "(needs attention)";

type Status = "none" | "merged" | "conflict" | "refused";
type Pull = { number: number; title: string; merged_at: string | null };

function env(name: string): string {
	const value = Deno.env.get(name);
	if (!value) throw new Error(`${name} is not set`);
	return value;
}

const repository = env("GITHUB_REPOSITORY");
const upstreamUrl = Deno.env.get("UPSTREAM_URL") ?? `https://github.com/${UPSTREAM}.git`;

async function tryGit(...args: string[]): Promise<{ success: boolean; output: string }> {
	const { success, stdout, stderr } = await new Deno.Command("git", { args, stdout: "piped", stderr: "piped" }).output();
	const decoder = new TextDecoder();
	return { success, output: (decoder.decode(stdout) + (success ? "" : decoder.decode(stderr))).trim() };
}

async function git(...args: string[]): Promise<string> {
	const { success, output } = await tryGit(...args);
	if (!success) throw new Error(`git ${args.join(" ")} failed: ${output}`);
	return output;
}

async function api<T>(path: string, method = "GET", body?: object): Promise<T> {
	const response = await fetch(`${env("GITHUB_API_URL")}/repos/${path}`, {
		method,
		headers: { Accept: "application/vnd.github+json", Authorization: `Bearer ${env("GITHUB_TOKEN")}`, "User-Agent": repository },
		body: body && JSON.stringify(body),
	});
	const text = await response.text();
	if (!response.ok) {
		const hint = text.includes("not permitted to create")
			? ' Turn on "Allow GitHub Actions to create and approve pull requests" in the settings of the repository, under Actions > General.'
			: "";
		throw new Error(`${method} ${path} failed with status ${response.status}: ${text}${hint}`);
	}
	return JSON.parse(text);
}

const mentions = (text: string, tag: string) => text.split(/[^\w.]+/).some((word) => word.replace(/\.$/, "") == tag);

const pulls = (state: "open" | "closed") =>
	api<Pull[]>(`${repository}/pulls?state=${state}&base=${MAIN}&head=${repository.split("/")[0]}:${BRANCH}&per_page=100`);

/** Whether the user has been told about a release already, or has closed its pull request without merging it. */
async function isKnown(tag: string, pull: Pull | undefined): Promise<boolean> {
	if (!pull) return (await pulls("closed")).some((closed) => !closed.merged_at && mentions(closed.title, tag));
	if (mentions(pull.title, tag)) return true;
	const comments = await api<{ body: string }[]>(`${repository}/issues/${pull.number}/comments?per_page=100`);
	return comments.some(({ body }) => mentions(body, tag));
}

async function prepare(): Promise<{ status: Status; tag: string; details: string }> {
	const { tag_name: tag } = await api<{ tag_name: string }>(`${UPSTREAM}/releases/latest`);
	if (!/^v\d+\.\d+\.\d+$/.test(tag)) throw new Error(`Unexpected name of a release: ${tag}`);

	await git("fetch", "--no-tags", "origin", `+refs/heads/${MAIN}:refs/remotes/origin/${MAIN}`);
	await git("fetch", "--no-tags", upstreamUrl, `+refs/tags/${tag}:refs/upstream/${tag}`);
	if ((await tryGit("merge-base", "--is-ancestor", `refs/upstream/${tag}`, `origin/${MAIN}`)).success) {
		console.log(`${tag} is already included`);
		return { status: "none", tag, details: "" };
	}

	const [pull] = await pulls("open");
	if (await isKnown(tag, pull)) {
		console.log(`${tag} was already reported`);
		return { status: "none", tag, details: "" };
	}

	// Continue with the open pull request, as conflicts may have been resolved there.
	if (pull) await git("fetch", "--no-tags", "origin", `+refs/heads/${BRANCH}:refs/remotes/origin/${BRANCH}`);
	await git("checkout", "--force", "-B", CANDIDATE, `origin/${pull ? BRANCH : MAIN}`);
	for (const [ref, name] of [
		[`origin/${MAIN}`, MAIN],
		[`refs/upstream/${tag}`, `OpenDeck ${tag}`],
	]) {
		const { success, output } = await tryGit("merge", "--no-edit", "-m", `Merge ${name}`, ref);
		if (success) continue;
		const files = await git("diff", "--name-only", "--diff-filter=U");
		if (!files) throw new Error(`Merging ${name} failed: ${output}`);
		await git("merge", "--abort");
		return { status: "conflict", tag, details: files };
	}

	const { success, output } = await tryGit("push", "--force", "origin", `HEAD:refs/heads/${CANDIDATE}`);
	if (success) return { status: "merged", tag, details: "" };
	// Workflows are not allowed to change workflows.
	if (output.includes("workflow"))
		return { status: "refused", tag, details: await git("diff", "--name-only", `origin/${MAIN}`, "HEAD", "--", ".github/workflows") };
	throw new Error(output);
}

async function report(status: Status, tag: string, details: string, passed: boolean) {
	const run = `${env("GITHUB_SERVER_URL")}/${repository}/actions/runs/${env("GITHUB_RUN_ID")}`;
	const release = `[OpenDeck ${tag}](https://github.com/${UPSTREAM}/releases/tag/${tag})`;
	const files = details
		.split("\n")
		.filter(Boolean)
		.map((file) => `- \`${file}\``)
		.join("\n");
	const [pull] = await pulls("open");
	const title = `Update to OpenDeck ${tag}`;

	if (status == "merged" && passed) {
		const body = `Includes all changes of ${release}.\n\nThe app was built and all tests passed. The installer for Windows is at the bottom of [this page](${run}).`;
		// An open pull request is only ever added to.
		await git("push", ...(pull ? [] : ["--force"]), "origin", `origin/${CANDIDATE}:refs/heads/${BRANCH}`);
		if (pull) await api(`${repository}/pulls/${pull.number}`, "PATCH", { title, body });
		else await api(`${repository}/pulls`, "POST", { title, body, head: BRANCH, base: MAIN });
	} else {
		const problem = {
			merged: `it could not be built, or a test failed. [This page](${run}) shows what went wrong.`,
			conflict: `these files were changed in both projects:\n\n${files}`,
			refused: `it changes these workflows, which has to be done by a person:\n\n${files}`,
			none: "",
		}[status];

		if (pull) {
			const body = `${release} is available, but was not added to this pull request, as ${problem}\n\nThis pull request is still at its last working version and can be merged.`;
			const stillWorks = !pull.title.endsWith(NEEDS_ATTENTION);
			await api(`${repository}/issues/${pull.number}/comments`, "POST", { body: stillWorks ? body : body.split("\n\nThis pull request is still")[0] });
		} else {
			if (status == "merged") {
				await git("push", "--force", "origin", `origin/${CANDIDATE}:refs/heads/${BRANCH}`);
			} else {
				// A pull request needs a commit, even if there is nothing to show yet.
				await git("checkout", "--force", "--detach", `origin/${MAIN}`);
				await git("commit", "--allow-empty", "-m", `Prepare update to OpenDeck ${tag}`);
				await git("push", "--force", "origin", `HEAD:refs/heads/${BRANCH}`);
			}
			const body = `${release} is available, but needs some work, as ${problem}\n\n**Do not merge this yet.**${
				status == "merged" ? "" : " It does not contain the update, and is where it can be merged by hand."
			}`;
			await api(`${repository}/pulls`, "POST", { title: `${title} ${NEEDS_ATTENTION}`, body, head: BRANCH, base: MAIN });
		}
	}
	if (status == "merged") await tryGit("push", "origin", "--delete", CANDIDATE);
}

if (Deno.args[0] == "prepare") {
	const { status, tag, details } = await prepare();
	console.log(`${tag}: ${status}\n${details}`);
	const output = `status=${status}\ntag=${tag}\ncandidate=${CANDIDATE}\ndetails<<END_OF_DETAILS\n${details}\nEND_OF_DETAILS\n`;
	await Deno.writeTextFile(env("GITHUB_OUTPUT"), output, { append: true });
} else if (Deno.args[0] == "report") {
	const status = env("STATUS") as Status;
	await git("fetch", "--no-tags", "origin", `+refs/heads/${MAIN}:refs/remotes/origin/${MAIN}`);
	if (status == "merged") await git("fetch", "--no-tags", "origin", `+refs/heads/${CANDIDATE}:refs/remotes/origin/${CANDIDATE}`);
	await report(status, env("TAG"), Deno.env.get("DETAILS") ?? "", Deno.env.get("PASSED") == "true");
} else {
	console.error("Usage: deno run -A scripts/update_upstream.ts <prepare|report>");
	Deno.exit(1);
}
