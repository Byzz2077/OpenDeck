//! Answers the bridge on a local port.

use super::tools;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use tiny_http::{Method, Request, Response, Server};

const MAX_BODY_SIZE: u64 = 8 * 1024 * 1024;

/// How the bridge reaches the running app. The token keeps other users and websites from using it.
#[derive(Serialize, Deserialize)]
pub struct Connection {
	pub port: u16,
	pub token: String,
}

#[derive(Serialize, Deserialize)]
pub struct Call {
	pub client: String,
	pub tool: String,
	pub arguments: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
pub struct Answer {
	pub text: String,
	pub failed: bool,
}

static STARTED: AtomicBool = AtomicBool::new(false);
static LAST_USED: Mutex<Option<(String, i64)>> = Mutex::new(None);

pub fn last_used() -> Option<(String, i64)> {
	LAST_USED.lock().unwrap().clone()
}

pub fn connection_file() -> PathBuf {
	crate::shared::config_dir().join("assistant.json")
}

/// Start answering, unless this was already done. Requests are refused while the assistant is turned off in the settings.
pub fn start() {
	if STARTED.swap(true, Ordering::Relaxed) {
		return;
	}
	if let Err(error) = listen() {
		STARTED.store(false, Ordering::Relaxed);
		log::error!("Failed to start the assistant: {error}");
	}
}

fn listen() -> Result<()> {
	let mut token = [0; 24];
	getrandom::fill(&mut token).map_err(|error| anyhow!("no random numbers available: {error}"))?;
	let token = token.iter().map(|byte| format!("{byte:02x}")).collect::<String>();

	let server = Server::http("127.0.0.1:0").map_err(|error| anyhow!("{error}"))?;
	let port = server.server_addr().to_ip().ok_or_else(|| anyhow!("no port"))?.port();

	let file = connection_file();
	let mut options = std::fs::OpenOptions::new();
	options.write(true).create(true).truncate(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(0o600);
	}
	serde_json::to_writer(options.open(file)?, &Connection { port, token: token.clone() })?;

	let runtime = tokio::runtime::Handle::current();
	std::thread::spawn(move || {
		for mut request in server.incoming_requests() {
			let response = if is_allowed(&request, &token) {
				let answer = match read_call(&mut request) {
					Ok(call) => runtime.block_on(answer(call)),
					Err(error) => Answer {
						text: format!("Invalid request: {error}"),
						failed: true,
					},
				};
				Response::from_string(serde_json::to_string(&answer).unwrap())
			} else {
				Response::from_string("").with_status_code(403)
			};
			let _ = request.respond(response);
		}
	});
	Ok(())
}

fn is_allowed(request: &Request, token: &str) -> bool {
	let header = |name: &'static str| request.headers().iter().find(|header| header.field.equiv(name)).map(|header| header.value.as_str());
	// Browsers always send the origin of the page with a request like this.
	request.method() == &Method::Post && header("Origin").is_none() && header("Authorization") == Some(&format!("Bearer {token}"))
}

fn read_call(request: &mut Request) -> Result<Call> {
	use std::io::Read;
	Ok(serde_json::from_reader(request.as_reader().take(MAX_BODY_SIZE))?)
}

async fn answer(call: Call) -> Answer {
	if !crate::store::get_settings().value.assistant {
		return Answer {
			text: "The assistant is turned off. The user can turn it on in the Assistant tab of OpenDeck.".to_owned(),
			failed: true,
		};
	}

	*LAST_USED.lock().unwrap() = Some((call.client.clone(), chrono::Utc::now().timestamp()));
	let result = tools::call(&call.client, &call.tool, call.arguments).await;
	super::notify();
	match result {
		Ok(text) => Answer { text, failed: false },
		Err(error) => Answer {
			text: format!("{error:#}"),
			failed: true,
		},
	}
}
