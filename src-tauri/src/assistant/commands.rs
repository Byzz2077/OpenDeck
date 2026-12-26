use super::drafts::{self, Change, Draft, Status};
use super::{server, setup};

use crate::events::frontend::Error;

use tauri::command;

#[derive(Clone, serde::Serialize)]
pub struct Overview {
	drafts: Vec<Draft>,
	/// The app that has used the assistant last, and when.
	last_used: Option<(String, i64)>,
}

pub fn overview() -> Overview {
	let mut drafts = drafts::all();
	drafts.reverse();
	Overview {
		drafts,
		last_used: server::last_used(),
	}
}

#[command]
pub fn get_assistant() -> Overview {
	overview()
}

#[command]
pub async fn get_draft_changes(id: u32) -> Result<Vec<Change>, Error> {
	Ok(drafts::changes(&drafts::get(id)?).await?)
}

#[command]
pub async fn accept_draft(id: u32, changes: Vec<Change>) -> Result<(), Error> {
	Ok(drafts::accept(id, &changes, false).await?)
}

/// Returns the number of keys that were left as they are, as they have been edited since the draft was accepted.
#[command]
pub async fn undo_draft(id: u32) -> Result<usize, Error> {
	Ok(drafts::undo(id).await?)
}

#[command]
pub fn deny_draft(id: u32) -> Result<(), Error> {
	Ok(drafts::update(id, |draft| {
		if draft.is_open() {
			draft.status = Status::Denied;
		}
	})?)
}

#[command]
pub fn restore_draft(id: u32) -> Result<(), Error> {
	Ok(drafts::update(id, |draft| {
		if draft.status == Status::Denied {
			draft.status = Status::Ready;
		}
	})?)
}

#[command]
pub fn request_draft_changes(id: u32, feedback: String) -> Result<(), Error> {
	Ok(drafts::update(id, |draft| {
		if draft.is_open() {
			draft.status = Status::Working;
			draft.feedback = Some(feedback);
		}
	})?)
}

#[command]
pub fn get_assistant_setup() -> Result<setup::Setup, Error> {
	Ok(setup::get()?)
}

#[command]
pub fn connect_claude(connect: bool) -> Result<setup::Setup, Error> {
	setup::connect_claude(connect)?;
	Ok(setup::get()?)
}
