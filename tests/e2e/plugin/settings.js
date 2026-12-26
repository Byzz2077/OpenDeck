const word = document.getElementById("word");

// Called by the app.
function connectElgatoStreamDeckSocket(port, uuid, registerEvent, info, actionInfo) {
	const { payload } = JSON.parse(actionInfo);
	word.value = payload.settings.word ?? "";

	const socket = new WebSocket(`ws://127.0.0.1:${port}`);
	socket.onopen = () => {
		socket.send(JSON.stringify({ event: registerEvent, uuid }));
		word.oninput = () => socket.send(JSON.stringify({ event: "setSettings", context: uuid, payload: { word: word.value } }));
		word.dataset.connected = "true";
	};
}
