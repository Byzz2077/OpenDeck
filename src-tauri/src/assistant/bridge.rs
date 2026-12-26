//! An MCP server on standard input and output, which AI apps start with `--mcp <connection file>`.
//!
//! It runs in a process of its own and must not use anything that needs the app to be running.

use super::server::{Answer, Call, Connection};
use super::tools;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

/// The first one is used if the AI app asks for a version that is not known.
const PROTOCOL_VERSIONS: [&str; 4] = ["2025-06-18", "2025-11-25", "2025-03-26", "2024-11-05"];

pub async fn run(connection_file: &str) -> Result<()> {
	let mut client = "An AI app".to_owned();
	let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
	let mut output = tokio::io::stdout();

	while let Some(line) = lines.next_line().await? {
		if line.trim().is_empty() {
			continue;
		}
		let response = match serde_json::from_str::<Value>(&line) {
			Ok(message) => {
				// Notifications and responses are not answered.
				let (Some(id), Some(method)) = (message.get("id"), message["method"].as_str()) else { continue };
				if method == "initialize" {
					let info = &message["params"]["clientInfo"];
					if let Some(name) = info["title"].as_str().or(info["name"].as_str()) {
						client = name.chars().take(60).collect();
					}
				}
				match respond(method, &message["params"], &client, connection_file).await {
					Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
					None => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "method not found" } }),
				}
			}
			Err(_) => json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } }),
		};
		output.write_all(format!("{response}\n").as_bytes()).await?;
		output.flush().await?;
	}
	Ok(())
}

async fn respond(method: &str, params: &Value, client: &str, connection_file: &str) -> Option<Value> {
	Some(match method {
		"initialize" => {
			let requested = params["protocolVersion"].as_str().unwrap_or_default();
			json!({
				"protocolVersion": if PROTOCOL_VERSIONS.contains(&requested) { requested } else { PROTOCOL_VERSIONS[0] },
				"capabilities": { "tools": {} },
				"serverInfo": { "name": "opendeck", "title": "OpenDeck", "version": env!("CARGO_PKG_VERSION") },
				"instructions": tools::INSTRUCTIONS,
			})
		}
		"ping" => json!({}),
		"tools/list" => json!({ "tools": tools::list() }),
		"tools/call" => {
			let call = Call {
				client: client.to_owned(),
				tool: params["name"].as_str().unwrap_or_default().to_owned(),
				arguments: params["arguments"].clone(),
			};
			let answer = forward(&call, connection_file).await.unwrap_or_else(|_| Answer {
				text: "OpenDeck is not running, or its assistant is turned off. Ask the user to open OpenDeck and turn it on in the Assistant tab.".to_owned(),
				failed: true,
			});
			json!({ "content": [{ "type": "text", "text": answer.text }], "isError": answer.failed })
		}
		_ => return None,
	})
}

async fn forward(call: &Call, connection_file: &str) -> Result<Answer> {
	// Read each time, as the app may have been restarted.
	let connection: Connection = serde_json::from_slice(&tokio::fs::read(connection_file).await.context("no connection file")?)?;
	let response = reqwest::Client::builder()
		.no_proxy()
		.build()?
		.post(format!("http://127.0.0.1:{}/", connection.port))
		.bearer_auth(connection.token)
		.json(call)
		.send()
		.await?
		.error_for_status()?;
	Ok(response.json().await?)
}
