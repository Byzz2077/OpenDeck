/// <reference lib="deno.ns" />

import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const APP = `${ROOT}src-tauri/target/debug/opendeck`;

export const DEVICE = "xx-1";
export const ECHO = "test.echo";
export const BAR = "test.bar";
export const DIAL = "test.dial";
export const MULTI_ACTION = "opendeck.multiaction";
export const TOGGLE_ACTION = "opendeck.toggleaction";
export const STARTER_PACK = "com.amansprojects.starterpack";
export const SWITCH_PROFILE = `${STARTER_PACK}.switchprofile`;
export const RUN_COMMAND = `${STARTER_PACK}.runcommand`;
export const OPEN_URL = `${STARTER_PACK}.openurl`;

// deno-lint-ignore no-explicit-any
type Json = any;

export const sleep = (milliseconds: number) => new Promise((resolve) => setTimeout(resolve, milliseconds));

/** Waits until a check returns something truthy, and returns that. */
export async function until<T>(description: string, check: () => T | Promise<T>, timeout = 15_000): Promise<NonNullable<T>> {
	const end = Date.now() + timeout;
	let problem: unknown;
	do {
		try {
			const result = await check();
			if (result) return result;
			problem = undefined;
		} catch (error) {
			problem = error;
		}
		await sleep(100);
	} while (Date.now() < end);
	throw new Error(`Timed out waiting until ${description}${problem ? `: ${problem}` : ""}`);
}

export const svg = (colour: string) =>
	`<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144"><rect width="144" height="144" fill="${colour}"/></svg>`;

/** An instance as it is saved in a profile. */
export function savedInstance(slot: string, uuid: string, settings: Json = {}, title: string | null = null): Json {
	const plugin = uuid.startsWith(STARTER_PACK) ? `${STARTER_PACK}.sdPlugin` : "test.sdPlugin";
	const icon = uuid == SWITCH_PROFILE ? "icons/switchProfile.png" : "icon.png";
	const state = {
		image: `plugins/${plugin}/${icon}`,
		name: "",
		text: "",
		show: true,
		colour: "#FFFFFF",
		alignment: "middle",
		family: "Liberation Sans",
		style: "Regular",
		size: "16",
	};
	return {
		context: `${slot}.0`,
		action: {
			name: uuid,
			uuid,
			plugin,
			tooltip: "",
			icon: state.image,
			visible_in_action_list: true,
			supported_in_multi_actions: true,
			property_inspector: uuid == ECHO ? `plugins/${plugin}/settings.html` : "",
			controllers: ["Keypad"],
			states: [state],
		},
		states: [{ ...state, text_override: title }],
		current_state: 0,
		settings,
		children: null,
	};
}

function freePort(): number {
	const listener = Deno.listen({ hostname: "127.0.0.1", port: 0 });
	const { port } = listener.addr;
	listener.close();
	return port;
}

/** The virtual device and the plugin that it belongs to. */
class Deck {
	readonly events: Json[] = [];
	#socket: WebSocket | undefined;
	#server: Deno.HttpServer<Deno.NetAddr>;

	constructor(readonly dials: number) {
		this.#server = Deno.serve({ hostname: "127.0.0.1", port: 0, onListen() {} }, (request) => {
			const { socket, response } = Deno.upgradeWebSocket(request);
			socket.onmessage = ({ data }) => {
				const event = JSON.parse(data);
				this.events.push(event);
				if (event.event == "ready") this.#socket = socket;
			};
			socket.onclose = () => {
				if (this.#socket == socket) this.#socket = undefined;
			};
			return response;
		});
	}

	get port() {
		return this.#server.addr.port;
	}

	async connect() {
		await until("the plugin has started", () => this.#socket, 40_000);
		this.send("registerDevice", { id: DEVICE, name: "Test Deck", rows: 2, columns: 4, encoders: this.dials, touchpoints: 2, infobars: 1, type: 9 });
	}

	send(event: string, payload: Json, context?: string) {
		this.#socket!.send(JSON.stringify({ event, context, payload }));
	}

	keyDown(position: number) {
		this.send("keyDown", { device: DEVICE, position });
	}

	keyUp(position: number) {
		this.send("keyUp", { device: DEVICE, position });
	}

	async press(position: number, milliseconds = 50) {
		this.keyDown(position);
		await sleep(milliseconds);
		this.keyUp(position);
	}

	/** Events that the plugin received about a slot, such as "Default.Keypad.0". */
	received(event: string, slot: string): Json[] {
		return this.events.filter((other) => other.event == event && other.context?.startsWith(`${DEVICE}.${slot}.`));
	}

	/** What a key currently shows, as a data URL. */
	image(position: number, controller = "Keypad"): string | null | undefined {
		return this.events.findLast((event) => event.event == "setImage" && event.position == position && event.controller == controller)?.image;
	}

	async close() {
		await this.#server.shutdown();
	}
}

/** An AI app that is connected to the assistant. */
export class AiApp {
	#process: Deno.ChildProcess;
	#input: WritableStreamDefaultWriter<Uint8Array>;
	#output: ReadableStreamDefaultReader<string>;
	#buffer = "";
	#id = 0;

	constructor(command: string, args: string[]) {
		this.#process = new Deno.Command(command, { args, stdin: "piped", stdout: "piped", stderr: "null" }).spawn();
		this.#input = this.#process.stdin.getWriter();
		this.#output = this.#process.stdout.pipeThrough(new TextDecoderStream()).getReader();
	}

	async request(method: string, params: Json = {}): Promise<Json> {
		const id = ++this.#id;
		await this.#input.write(new TextEncoder().encode(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`));
		while (!this.#buffer.includes("\n")) {
			const { value, done } = await this.#output.read();
			if (done) throw new Error("The connection was closed");
			this.#buffer += value;
		}
		const end = this.#buffer.indexOf("\n");
		const message = JSON.parse(this.#buffer.slice(0, end));
		this.#buffer = this.#buffer.slice(end + 1);
		if (message.id != id) throw new Error(`Expected an answer to ${id}, but got ${message.id}`);
		return message;
	}

	/** Uses a tool, and throws its message if it is refused. */
	async use(tool: string, args: Json = {}): Promise<Json> {
		const { result } = await this.request("tools/call", { name: tool, arguments: args });
		const text = result.content[0].text;
		if (result.isError) throw new Error(text);
		return JSON.parse(text);
	}

	async slots(profile = "Default"): Promise<{ [slot: string]: Json }> {
		return (await this.use("get_profile", { profile })).slots;
	}

	async close() {
		await this.#input.close();
		await this.#output.cancel();
		await this.#process.status;
	}
}

type Options = {
	settings?: Json;
	profiles?: { [id: string]: { [position: number]: Json } };
	/** Other files of the configuration. */
	files?: { [path: string]: Json };
	dials?: number;
};

export class App {
	readonly home = Deno.makeTempDirSync({ prefix: "opendeck-test-" });
	readonly config = `${this.home}/.config/opendeck`;
	readonly deck: Deck;
	#driver: Deno.ChildProcess | undefined;
	#driverPort = 0;
	#nativePort = 0;
	#session = "";
	#ai: AiApp[] = [];

	constructor({ settings = {}, profiles = {}, files = {}, dials = 0 }: Options) {
		this.deck = new Deck(dials);
		const plugin = `${this.config}/plugins/test.sdPlugin`;
		Deno.mkdirSync(plugin, { recursive: true });
		for (const { name } of Deno.readDirSync(`${ROOT}tests/e2e/plugin`)) Deno.copyFileSync(`${ROOT}tests/e2e/plugin/${name}`, `${plugin}/${name}`);
		Deno.copyFileSync(`${ROOT}static/cube.png`, `${plugin}/icon.png`);
		Deno.chmodSync(`${plugin}/plugin.ts`, 0o755);

		const { version } = JSON.parse(Deno.readTextFileSync(`${ROOT}plugins/${STARTER_PACK}.sdPlugin/assets/manifest.json`).replace("Version", "version"));
		this.write("settings.json", { version, language: "en", background: false, statistics: false, updatecheck: false, ...settings });
		for (const [id, keys] of Object.entries(profiles)) {
			this.write(`profiles/${DEVICE}/${id}.json`, { keys: Array.from({ length: 10 }, (_, i) => keys[i] ?? null), sliders: [], infobars: [null] });
		}
		for (const [path, contents] of Object.entries(files)) this.write(path, contents);
	}

	read(path: string): Json {
		return JSON.parse(Deno.readTextFileSync(`${this.config}/${path}`));
	}

	write(path: string, contents: Json) {
		Deno.mkdirSync(`${this.config}/${path}`.replace(/\/[^/]+$/, ""), { recursive: true });
		Deno.writeTextFileSync(`${this.config}/${path}`, JSON.stringify(contents));
	}

	/** The files in a folder of the configuration. */
	files(path: string): string[] {
		try {
			return [...Deno.readDirSync(`${this.config}/${path}`)].map(({ name }) => name).sort();
		} catch {
			return [];
		}
	}

	async start() {
		// New ports each time, as the previous driver may take a moment to let go of its own.
		this.#driverPort = freePort();
		this.#nativePort = freePort();
		this.#driver = new Deno.Command("tauri-driver", {
			args: ["--port", `${this.#driverPort}`, "--native-port", `${this.#nativePort}`],
			env: {
				HOME: this.home,
				XDG_CONFIG_HOME: `${this.home}/.config`,
				XDG_DATA_HOME: `${this.home}/.local/share`,
				XDG_CACHE_HOME: `${this.home}/.cache`,
				OPENDECK_TEST_PORT: `${this.deck.port}`,
			},
			stdout: "null",
			stderr: "null",
		}).spawn();
		await until("the driver has started", async () => (await fetch(`http://127.0.0.1:${this.#driverPort}/status`).then((response) => response.text())) != "");
		const { sessionId } = await this.#request("POST", "/session", { capabilities: { alwaysMatch: { "tauri:options": { application: APP } } } });
		this.#session = `/session/${sessionId}`;
		await this.deck.connect();
		await until("the deck is shown", () => this.script("return document.querySelectorAll('[role=gridcell]').length == arguments[0]", 11 + this.deck.dials));
	}

	/** Ends the app without giving it time to save anything. */
	async stop() {
		const running = async () => (await new Deno.Command("pgrep", { args: ["-f", `^${APP}$`], stdout: "null" }).output()).success;
		if (this.#session) await this.#request("DELETE", this.#session).catch(() => {});
		this.#session = "";
		try {
			this.#driver?.kill();
		} catch {
			// It has already ended.
		}
		await this.#driver?.status;
		this.#driver = undefined;
		// It starts the driver of the browser engine, which does not always end with it.
		await new Deno.Command("pkill", { args: ["-f", `WebKitWebDriver --port=${this.#nativePort}`] }).output();
		// Only one can run at a time.
		if (await running()) {
			await new Deno.Command("pkill", { args: ["-KILL", "-f", `^${APP}$`] }).output();
			await until("the app was stopped", async () => !(await running()));
		}
	}

	async close() {
		await Promise.all(this.#ai.map((ai) => ai.close()));
		await this.stop();
		await this.deck.close();
		await Deno.remove(this.home, { recursive: true });
	}

	async #request(method: string, path: string, body: Json = {}): Promise<Json> {
		const response = await fetch(`http://127.0.0.1:${this.#driverPort}${path}`, { method, body: method == "POST" ? JSON.stringify(body) : undefined });
		const { value } = await response.json();
		if (!response.ok) throw new Error(value?.message || value?.error || `${method} ${path} failed`);
		return value;
	}

	/** Runs a script in the window, and returns its result. */
	script(script: string, ...args: Json[]): Promise<Json> {
		return this.#request("POST", `${this.#session}/execute/sync`, { script, args });
	}

	/** Runs a command of the backend in the same way as the window does. */
	async invoke(command: string, args: Json = {}): Promise<Json> {
		const id = `result${crypto.randomUUID()}`;
		await this.script(
			`const [id, command, args] = arguments;
			window.__TAURI_INTERNALS__.invoke(command, args).then(
				(value) => (window[id] = { value }),
				(error) => (window[id] = { error: String(error) }),
			);`,
			id,
			command,
			args,
		);
		const { value, error } = await until(`${command} has finished`, () => this.script("return window[arguments[0]]", id));
		if (error) throw new Error(error);
		return value;
	}

	async screenshot(path: string) {
		Deno.writeFileSync(path, Buffer.from(await this.#request("GET", `${this.#session}/screenshot`), "base64"));
	}

	/** Runs something inside of a property inspector. */
	async inPropertyInspector<T>(callback: () => Promise<T>): Promise<T> {
		const frame = await until("the property inspector is shown", () =>
			this.script("return [...document.querySelectorAll('iframe')].find((frame) => frame.src.startsWith('http') && frame.clientHeight > 0) ?? null"),
		);
		await this.#request("POST", `${this.#session}/frame`, { id: frame });
		try {
			return await callback();
		} finally {
			await this.#request("POST", `${this.#session}/frame`, { id: null });
		}
	}

	/** Clicks something by its text or label. An exact match is preferred. */
	async click(label: string, selector = "button") {
		await until(`"${label}" can be clicked`, () =>
			this.script(
				`const [label, selector] = arguments;
				const text = (element) => [element.innerText.trim(), element.getAttribute("aria-label") ?? ""];
				const elements = [...document.querySelectorAll(selector)].filter((element) => element.getClientRects().length && !element.disabled);
				const element = elements.find((element) => text(element).includes(label)) ?? elements.find((element) => text(element).join(" ").includes(label));
				element?.focus();
				element?.click();
				return !!element;`,
				label,
				selector,
			),
		);
	}

	/** Types into a field, in place of what is there. */
	async type(selector: string, text: string) {
		await until(`there is a field ${selector}`, () =>
			this.script(
				`const field = [...document.querySelectorAll(arguments[0])].find((field) => field.getClientRects().length);
				if (!field) return false;
				field.focus();
				field.value = arguments[1];
				field.dispatchEvent(new Event("input", { bubbles: true }));
				return true;`,
				selector,
				text,
			),
		);
	}

	/** Selects a key that has an action, counted from 0. */
	async selectKey(position: number) {
		// The deck may just be loading a profile, which clears the selection.
		await until(`key ${position + 1} is selected`, () =>
			this.script(
				`const [position] = arguments;
				const panel = document.querySelector("#key-panel-look");
				if (panel?.querySelector("textarea") && panel.innerText.includes("Key " + (position + 1))) return true;
				const key = document.querySelectorAll("[role=gridcell]")[position];
				key?.focus();
				key?.click();
				return false;`,
				position,
			),
		);
	}

	setTitle(title: string) {
		return this.type("#key-panel-look textarea", title);
	}

	/** Waits until a text is visible in the window. */
	sees(text: string) {
		return until(`"${text}" is shown`, () => this.script("return document.body.innerText.includes(arguments[0])", text));
	}

	/** Connects an AI app in the same way as Claude Desktop would. */
	async connectAi(): Promise<AiApp> {
		await until("the assistant has started", () => this.files("").includes("assistant.json"));
		const ai = new AiApp(APP, ["--mcp", `${this.config}/assistant.json`]);
		this.#ai.push(ai);
		await ai.request("initialize", { protocolVersion: "2025-06-18", clientInfo: { name: "test", title: "Test AI" }, capabilities: {} });
		return ai;
	}
}

/** Defines a test that has the app to itself. */
export function test(name: string, options: Options, run: (app: App) => Promise<void>) {
	Deno.test({
		name,
		// The driver and the app are separate processes, which are ended below.
		sanitizeOps: false,
		sanitizeResources: false,
		async fn() {
			const app = new App(options);
			try {
				await app.start();
				await run(app);
			} catch (error) {
				const folder = Deno.env.get("E2E_SCREENSHOTS");
				if (folder) {
					Deno.mkdirSync(folder, { recursive: true });
					await app.screenshot(`${folder}/${name.replaceAll(/\W+/g, "-")}.png`).catch(() => {});
				}
				throw error;
			} finally {
				await app.close();
			}
		},
	});
}
