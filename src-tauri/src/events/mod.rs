pub mod frontend;
pub mod inbound;
pub mod outbound;

use inbound::RegisterEvent;

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

use futures::{SinkExt, StreamExt, stream::SplitSink};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

static PLUGINS: LazyLock<Clients> = LazyLock::new(Clients::default);
static PROPERTY_INSPECTORS: LazyLock<Clients> = LazyLock::new(Clients::default);

enum Client {
	Connected(UnboundedSender<Message>),
	/// Messages for a client that is expected to connect soon.
	Waiting(VecDeque<Message>),
}

/// Plugins or property inspectors that messages are sent to, by their IDs.
#[derive(Default)]
struct Clients(Mutex<HashMap<String, Client>>);

impl Clients {
	/// The number of messages that are kept for a client. Some never connect, such as plugins that fail to start.
	const MAX_WAITING: usize = 1000;

	fn send(&self, id: &str, message: Message) {
		let mut clients = self.0.lock().unwrap();
		let waiting = match clients.get_mut(id) {
			Some(Client::Connected(sender)) => match sender.send(message) {
				Ok(()) => return,
				Err(error) => VecDeque::from([error.0]),
			},
			Some(Client::Waiting(messages)) => {
				if messages.len() == Self::MAX_WAITING {
					messages.pop_front();
				}
				messages.push_back(message);
				return;
			}
			None => VecDeque::from([message]),
		};
		clients.insert(id.to_owned(), Client::Waiting(waiting));
	}

	fn is_connected(&self, id: &str) -> bool {
		matches!(self.0.lock().unwrap().get(id), Some(Client::Connected(sender)) if !sender.is_closed())
	}

	/// Send messages to a client from now on, and those that it has missed. This replaces an earlier connection of it.
	fn connect(&self, id: &str, sender: UnboundedSender<Message>) {
		if let Some(Client::Waiting(messages)) = self.0.lock().unwrap().insert(id.to_owned(), Client::Connected(sender.clone())) {
			for message in messages {
				let _ = sender.send(message);
			}
		}
	}

	/// Forget a connection that has ended, unless the client has connected again already.
	fn disconnect(&self, id: &str, ended: &UnboundedSender<Message>) {
		let mut clients = self.0.lock().unwrap();
		if matches!(clients.get(id), Some(Client::Connected(sender)) if sender.same_channel(ended)) {
			clients.remove(id);
		}
	}

	/// Close the connection of a client, and drop the messages that were kept for it.
	fn forget(&self, id: &str) {
		if let Some(Client::Connected(sender)) = self.0.lock().unwrap().remove(id) {
			let _ = sender.send(Message::Close(None));
		}
	}
}

pub async fn registered_plugins() -> Vec<String> {
	let plugins = PLUGINS.0.lock().unwrap();
	plugins.iter().filter(|(_, client)| matches!(client, Client::Connected(_))).map(|(id, _)| id.clone()).collect()
}

pub fn is_registered(plugin: &str) -> bool {
	PLUGINS.is_connected(plugin)
}

/// Forget a plugin once its process has been stopped. Events that are sent from now on are kept for its replacement, which must not
/// get the ones from before, such as keys that were pressed while the plugin was not running.
pub fn forget_plugin(uuid: &str) {
	PLUGINS.forget(uuid);
}

/// Spawn a task that writes messages to a WebSocket in order.
/// Senders never wait on the socket, so a plugin that stops reading cannot block events to other plugins.
fn spawn_writer(mut sink: SplitSink<WebSocketStream<TcpStream>, Message>) -> UnboundedSender<Message> {
	let (tx, mut rx) = unbounded_channel::<Message>();
	tokio::spawn(async move {
		while let Some(message) = rx.recv().await {
			if sink.send(message).await.is_err() {
				break;
			}
		}
	});
	tx
}

/// Register a plugin or property inspector to send and receive events with its WebSocket.
pub async fn register_plugin(event: RegisterEvent, stream: WebSocketStream<TcpStream>) {
	let (write, read) = stream.split();
	let sender = spawn_writer(write);
	match event {
		RegisterEvent::RegisterPlugin { uuid } => {
			if PLUGINS.is_connected(&uuid) {
				log::error!("Plugin {} is already registered; ignoring duplicate registration", uuid);
				return;
			}
			log::debug!("Registered plugin {}", uuid);
			PLUGINS.connect(&uuid, sender.clone());
			tokio::spawn(async move {
				let uuid = uuid;
				read.for_each(|event| inbound::process_incoming_message(event, &uuid, false)).await;
				PLUGINS.disconnect(&uuid, &sender);
			});
		}
		RegisterEvent::RegisterPropertyInspector { uuid } => {
			// It is loaded again at times, and the new one may be faster than the end of the old one.
			PROPERTY_INSPECTORS.connect(&uuid, sender.clone());
			tokio::spawn(async move {
				let uuid = uuid;
				read.for_each(|event| inbound::process_incoming_message_pi(event, &uuid)).await;
				PROPERTY_INSPECTORS.disconnect(&uuid, &sender);
			});
		}
	};
}

#[cfg(test)]
mod tests {
	use super::*;

	use tokio::sync::mpsc::UnboundedReceiver;

	fn received(receiver: &mut UnboundedReceiver<Message>) -> Vec<String> {
		std::iter::from_fn(|| receiver.try_recv().ok()).map(|message| message.to_string()).collect()
	}

	#[test]
	fn messages_are_kept_until_a_client_connects() {
		let clients = Clients::default();
		clients.send("a", "one".into());
		clients.send("a", "two".into());
		assert!(!clients.is_connected("a"));
		let (sender, mut receiver) = unbounded_channel();
		clients.connect("a", sender);
		clients.send("a", "three".into());
		assert!(clients.is_connected("a"));
		assert_eq!(received(&mut receiver), ["one", "two", "three"]);
	}

	#[test]
	fn messages_do_not_pile_up() {
		let clients = Clients::default();
		for i in 0..Clients::MAX_WAITING + 5 {
			clients.send("a", i.to_string().into());
		}
		let (sender, mut receiver) = unbounded_channel();
		clients.connect("a", sender);
		let received = received(&mut receiver);
		assert_eq!((received.len(), received[0].as_str()), (Clients::MAX_WAITING, "5"));
	}

	#[test]
	fn restarted_clients_do_not_get_old_messages() {
		let clients = Clients::default();
		clients.send("a", "old".into());
		clients.forget("a");
		clients.send("a", "new".into());
		let (sender, mut receiver) = unbounded_channel();
		clients.connect("a", sender);
		assert_eq!(received(&mut receiver), ["new"]);
	}

	#[test]
	fn the_end_of_an_old_connection_does_not_affect_the_new_one() {
		let clients = Clients::default();
		let (old, old_receiver) = unbounded_channel();
		clients.connect("a", old.clone());
		let (new, mut receiver) = unbounded_channel();
		clients.connect("a", new);
		drop(old_receiver);
		clients.disconnect("a", &old);
		clients.send("a", "message".into());
		assert_eq!(received(&mut receiver), ["message"]);
	}

	#[test]
	fn messages_for_a_broken_connection_are_kept() {
		let clients = Clients::default();
		let (sender, receiver) = unbounded_channel();
		clients.connect("a", sender);
		drop(receiver);
		assert!(!clients.is_connected("a"));
		clients.send("a", "message".into());
		let (sender, mut receiver) = unbounded_channel();
		clients.connect("a", sender);
		assert_eq!(received(&mut receiver), ["message"]);
	}
}
