/// <reference lib="deno.ns" />

import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";

// Runs the script against local repositories and a minimal version of the GitHub API.

const SCRIPT = fileURLToPath(new URL("../scripts/update_upstream.ts", import.meta.url));

type Pull = { number: number; title: string; body: string; state: "open" | "closed"; merged_at: string | null; comments: { body: string }[] };

class Project {
	readonly folder = Deno.makeTempDirSync();
	readonly pulls: Pull[] = [];
	release = "v1.0.0";
	#server = Deno.serve({ hostname: "127.0.0.1", port: 0, onListen() {} }, (request) => this.#answer(request));

	git(repository: string, ...args: string[]): string {
		const { success, stdout, stderr } = new Deno.Command("git", {
			args: ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "init.defaultBranch=main", ...args],
			cwd: `${this.folder}/${repository}`,
			stdout: "piped",
			stderr: "piped",
		}).outputSync();
		if (!success) throw new Error(new TextDecoder().decode(stderr));
		return new TextDecoder().decode(stdout).trim();
	}

	commit(repository: string, files: { [name: string]: string }, tag?: string) {
		for (const [name, contents] of Object.entries(files)) Deno.writeTextFileSync(`${this.folder}/${repository}/${name}`, contents);
		this.git(repository, "add", "--all");
		this.git(repository, "commit", "--message", tag ?? "Change");
		if (tag) {
			this.git(repository, "tag", tag);
			this.release = tag;
		}
	}

	/** Changes a branch of the fork, like the user would. */
	change(files: { [name: string]: string }, branch = "main") {
		this.git("user", "fetch", "origin");
		this.git("user", "checkout", "--force", "-B", branch, `origin/${branch}`);
		this.commit("user", files);
		this.git("user", "push", "origin", branch);
	}

	constructor() {
		for (const name of ["upstream", "fork.git"]) Deno.mkdirSync(`${this.folder}/${name}`);
		this.git("upstream", "init");
		this.commit("upstream", { "a.txt": "1\n", "b.txt": "1\n" }, "v1.0.0");
		this.git("fork.git", "init", "--bare");
		this.git("upstream", "push", `${this.folder}/fork.git`, "main");
		for (const name of ["user", "runner"]) this.git(".", "clone", "fork.git", name);
		this.git("runner", "config", "user.name", "Test");
		this.git("runner", "config", "user.email", "test@example.com");
		this.change({ "fork.txt": "1\n" });
	}

	async #answer(request: Request): Promise<Response> {
		const { pathname, searchParams } = new URL(request.url);
		const path = pathname.replace(/^\/repos\//, "");
		const body = request.method == "GET" ? undefined : await request.json();
		const pull = this.pulls.find(({ number }) => path.split("/").includes(`${number}`));
		if (path == "nekename/OpenDeck/releases/latest") return Response.json({ tag_name: this.release });
		if (path == "me/fork/pulls" && request.method == "GET") {
			assert.equal(searchParams.get("head"), "me:update-upstream");
			return Response.json(this.pulls.filter(({ state }) => state == searchParams.get("state")));
		}
		if (path == "me/fork/pulls") {
			this.pulls.push({ number: this.pulls.length + 1, state: "open", merged_at: null, comments: [], ...body });
			return Response.json({});
		}
		if (pull && path == `me/fork/pulls/${pull.number}`) return Response.json(Object.assign(pull, body));
		if (pull && path == `me/fork/issues/${pull.number}/comments`) {
			if (body) pull.comments.push(body);
			return Response.json(pull.comments);
		}
		return new Response("Not found", { status: 404 });
	}

	async #script(step: string, extra: { [name: string]: string } = {}) {
		const output = `${this.folder}/output`;
		await Deno.writeTextFile(output, "");
		const { success, stderr } = await new Deno.Command(Deno.execPath(), {
			args: ["run", "--allow-all", "--no-config", SCRIPT, step],
			cwd: `${this.folder}/runner`,
			env: {
				GITHUB_API_URL: `http://127.0.0.1:${this.#server.addr.port}`,
				GITHUB_OUTPUT: output,
				GITHUB_REPOSITORY: "me/fork",
				GITHUB_RUN_ID: "1",
				GITHUB_SERVER_URL: "https://github.com",
				GITHUB_TOKEN: "token",
				UPSTREAM_URL: `${this.folder}/upstream`,
				...extra,
			},
			stdout: "null",
			stderr: "piped",
		}).output();
		if (!success) throw new Error(new TextDecoder().decode(stderr));
		return await Deno.readTextFile(output);
	}

	/** Runs the whole workflow, and returns how far it got. */
	async update({ testsPass = true } = {}): Promise<string> {
		const output = await this.#script("prepare");
		const [, STATUS] = /^status=(.*)$/m.exec(output)!;
		const [, DETAILS] = /END_OF_DETAILS\n([^]*)\nEND_OF_DETAILS/.exec(output)!;
		if (STATUS != "none") await this.#script("report", { STATUS, DETAILS, TAG: this.release, PASSED: `${STATUS == "merged" && testsPass}` });
		return STATUS;
	}

	/** The contents of a file in a branch of the fork. */
	read(file: string, branch = "update-upstream"): string {
		return this.git("fork.git", "show", `${branch}:${file}`);
	}

	/** Merges the open pull request, like the user would. */
	merge() {
		this.git("user", "fetch", "origin");
		this.git("user", "checkout", "--force", "-B", "main", "origin/main");
		this.git("user", "merge", "--no-edit", "origin/update-upstream");
		this.git("user", "push", "origin", "main");
		Object.assign(this.pulls.find(({ state }) => state == "open")!, { state: "closed", merged_at: "now" });
	}

	async close() {
		await this.#server.shutdown();
		await Deno.remove(this.folder, { recursive: true });
	}
}

function test(name: string, run: (project: Project) => Promise<void>) {
	Deno.test(name, async () => {
		const project = new Project();
		try {
			await run(project);
			// Whatever happens, only the user changes the main branch, and nothing is left behind.
			const branches = project.git("fork.git", "branch", "--format=%(refname:short)").split("\n");
			assert.deepEqual(
				branches.filter((branch) => !["main", "update-upstream"].includes(branch)),
				[],
			);
		} finally {
			await project.close();
		}
	});
}

test("Nothing happens without a new release", async (project) => {
	assert.equal(await project.update(), "none");
	assert.equal(project.pulls.length, 0);
});

test("A new release becomes a pull request", async (project) => {
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	assert.equal(await project.update(), "merged");
	const [pull] = project.pulls;
	assert.equal(pull.title, "Update to OpenDeck v1.0.1");
	assert.match(pull.body, /all tests passed/);
	assert.equal(project.read("a.txt"), "2");
	assert.equal(project.read("fork.txt"), "1");
	assert.equal(project.read("a.txt", "main"), "1");

	assert.equal(await project.update(), "none");
	project.merge();
	assert.equal(await project.update(), "none");
	assert.equal(project.pulls.length, 1);
});

test("A forgotten pull request moves on to the next release", async (project) => {
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	await project.update();
	project.change({ "fork.txt": "2\n" });
	project.commit("upstream", { "b.txt": "2\n" }, "v1.0.2");
	assert.equal(await project.update(), "merged");
	assert.deepEqual(
		project.pulls.map(({ title }) => title),
		["Update to OpenDeck v1.0.2"],
	);
	assert.deepEqual(
		["a.txt", "b.txt", "fork.txt"].map((file) => project.read(file)),
		["2", "2", "2"],
	);

	project.merge();
	assert.equal(await project.update(), "none");
});

test("A conflict is reported, and what was done by hand is kept", async (project) => {
	project.change({ "a.txt": "mine\n" });
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	assert.equal(await project.update(), "conflict");
	const [pull] = project.pulls;
	assert.equal(pull.title, "Update to OpenDeck v1.0.1 (needs attention)");
	assert.match(pull.body, /`a\.txt`/);
	assert.equal(project.read("a.txt"), "mine");
	assert.equal(await project.update(), "none");

	// The user resolves it in the pull request.
	project.git("user", "fetch", "origin");
	project.git("user", "checkout", "--force", "-B", "update-upstream", "origin/update-upstream");
	project.git("user", "pull", "--no-rebase", "--strategy-option=ours", "--no-edit", `${project.folder}/upstream`, "refs/tags/v1.0.1");
	project.git("user", "push", "origin", "update-upstream");
	project.change({ "a.txt": "mine and 2\n" }, "update-upstream");
	assert.equal(await project.update(), "none");

	project.commit("upstream", { "b.txt": "3\n" }, "v1.0.2");
	assert.equal(await project.update(), "merged");
	assert.equal(pull.title, "Update to OpenDeck v1.0.2");
	assert.equal(project.read("a.txt"), "mine and 2");
	assert.equal(project.read("b.txt"), "3");
});

test("A pull request stays at its last working version", async (project) => {
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	await project.update();
	const [pull] = project.pulls;

	project.commit("upstream", { "a.txt": "broken\n" }, "v1.0.2");
	assert.equal(await project.update({ testsPass: false }), "merged");
	assert.equal(pull.title, "Update to OpenDeck v1.0.1");
	assert.equal(project.read("a.txt"), "2");
	assert.equal(pull.comments.length, 1);
	assert.match(pull.comments[0].body, /v1\.0\.2.*a test failed/s);
	assert.match(pull.comments[0].body, /can be merged/);
	assert.equal(await project.update(), "none");
	assert.equal(pull.comments.length, 1);

	project.commit("upstream", { "a.txt": "fixed\n" }, "v1.0.3");
	assert.equal(await project.update(), "merged");
	assert.equal(pull.title, "Update to OpenDeck v1.0.3");
	assert.equal(project.read("a.txt"), "fixed");
});

test("A release that fails its tests is marked", async (project) => {
	project.commit("upstream", { "a.txt": "broken\n" }, "v1.0.1");
	assert.equal(await project.update({ testsPass: false }), "merged");
	assert.equal(project.pulls[0].title, "Update to OpenDeck v1.0.1 (needs attention)");
	assert.match(project.pulls[0].body, /Do not merge this yet/);
	assert.equal(project.read("a.txt"), "broken");
});

test("A release that GitHub does not let the workflow push is reported", async (project) => {
	const hook = `${project.folder}/fork.git/hooks/update`;
	Deno.writeTextFileSync(
		hook,
		'#!/bin/sh\n[ "$1" != refs/heads/update-upstream-candidate ] || { echo "refusing to allow a GitHub App to update workflow" >&2; exit 1; }\n',
	);
	Deno.chmodSync(hook, 0o755);
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	assert.equal(await project.update(), "refused");
	assert.equal(project.pulls[0].title, "Update to OpenDeck v1.0.1 (needs attention)");
	assert.match(project.pulls[0].body, /by a person/);
	assert.equal(await project.update(), "none");
});

test("A release that the user does not want is skipped", async (project) => {
	project.commit("upstream", { "a.txt": "2\n" }, "v1.0.1");
	await project.update();
	project.pulls[0].state = "closed";
	assert.equal(await project.update(), "none");

	// It is not mistaken for another one that starts in the same way.
	project.commit("upstream", { "b.txt": "2\n" }, "v1.0.10");
	assert.equal(await project.update(), "merged");
	assert.equal(project.pulls[1].title, "Update to OpenDeck v1.0.10");
});
