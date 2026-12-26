#!/usr/bin/env -S deno run --allow-net --allow-env
/// <reference lib="deno.ns" />

// Passes messages between the app and the tests, which decide what this plugin does.

const parameters = new Map<string, string>();
for (let i = 0; i < Deno.args.length; i += 2) parameters.set(Deno.args[i], Deno.args[i + 1]);

const tests = new WebSocket(`ws://127.0.0.1:${Deno.env.get("OPENDECK_TEST_PORT")}`);
await new Promise((resolve, reject) => {
	tests.onopen = resolve;
	tests.onerror = reject;
});

const app = new WebSocket(`ws://127.0.0.1:${parameters.get("-port")}`);
app.onmessage = ({ data }) => tests.send(data);
app.onopen = () => {
	app.send(JSON.stringify({ event: parameters.get("-registerEvent"), uuid: parameters.get("-pluginUUID") }));
	tests.onmessage = ({ data }) => app.send(data);
	tests.send(JSON.stringify({ event: "ready" }));
};
app.onclose = tests.onclose = () => Deno.exit();
