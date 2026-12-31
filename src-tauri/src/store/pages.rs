//! Profiles that belong together as pages, in the order that the user has chosen.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSet {
	pub name: String,
	/// The IDs of the profiles. There are at least two of them, and none of them is in another set.
	pub pages: Vec<String>,
}

/// Leaves out what does not make sense, such as profiles that were deleted or are in several sets.
pub fn clean_up(sets: Vec<PageSet>, exists: impl Fn(&str) -> bool) -> Vec<PageSet> {
	let mut cleaned: Vec<PageSet> = vec![];
	for PageSet { name, pages } in sets {
		let mut kept: Vec<String> = vec![];
		for id in pages {
			if exists(&id) && !kept.contains(&id) && !cleaned.iter().any(|set| set.pages.contains(&id)) {
				kept.push(id);
			}
		}
		if kept.len() > 1 {
			cleaned.push(PageSet { name, pages: kept });
		}
	}
	cleaned
}

/// The page that is a number of pages after another one. The first page follows the last one.
pub fn neighbour(sets: &[PageSet], current: &str, offset: i32) -> Option<String> {
	sets.iter().find_map(|set| {
		let index = set.pages.iter().position(|id| id == current)?;
		Some(set.pages[(index as i32 + offset).rem_euclid(set.pages.len() as i32) as usize].clone())
	})
}

/// Finds pages by the names of their profiles, such as "Video_Editing_Page_2". This is only done once for each device, as pages were
/// connected like this before the user could choose them.
pub fn from_names(mut ids: Vec<String>) -> Vec<PageSet> {
	ids.sort();
	let mut sets: BTreeMap<(String, String), Vec<(u32, String)>> = BTreeMap::new();
	for id in ids {
		let (folder, name) = id.split_once('/').unwrap_or(("", &id));
		let (set, number) = split_page(name).unwrap_or((name, 0));
		sets.entry((folder.to_owned(), readable(set))).or_default().push((number, id.clone()));
	}
	sets.into_iter()
		.filter(|(_, pages)| pages.len() > 1)
		.map(|((_, name), mut pages)| {
			pages.sort_by_key(|(number, _)| *number);
			PageSet {
				name,
				pages: pages.into_iter().map(|(_, id)| id).collect(),
			}
		})
		.collect()
}

/// Splits a name such as "Streaming Page 1" into "Streaming" and the number.
fn split_page(name: &str) -> Option<(&str, u32)> {
	let is_space = |character: char| character == '_' || character.is_whitespace();
	let before = name.trim_end_matches(|character: char| character.is_ascii_digit());
	let number = name[before.len()..].parse().ok()?;
	let before = before.trim_end_matches(is_space);
	let word = ["page", "seite"].into_iter().find(|word| {
		before
			.len()
			.checked_sub(word.len())
			.and_then(|start| before.get(start..))
			.is_some_and(|end| end.eq_ignore_ascii_case(word))
	})?;
	let before = &before[..before.len() - word.len()];
	let set = before.trim_end_matches(is_space);
	(set.len() < before.len() && !set.is_empty()).then_some((set, number))
}

fn readable(name: &str) -> String {
	let name = name.replace('_', " ");
	let mut characters = name.trim().chars();
	characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn set(name: &str, pages: &[&str]) -> PageSet {
		PageSet {
			name: name.to_owned(),
			pages: pages.iter().map(|id| id.to_string()).collect(),
		}
	}

	#[test]
	fn pages_are_found_by_their_names_once() {
		let ids = [
			"Default",
			"video_editing_Page_10",
			"video_editing_Page_2",
			"Steam",
			"Steam Page 2",
			"Work/Mail_seite1",
			"Work/Mail_seite2",
			"Mail_seite3",
			"Homepage 1",
			"Homepage 2",
			"Page 1",
			"Page 2",
			"Tools_Images",
			"Tools_Text",
		];
		assert_eq!(
			from_names(ids.map(str::to_owned).to_vec()),
			[
				set("Steam", &["Steam", "Steam Page 2"]),
				set("Video editing", &["video_editing_Page_2", "video_editing_Page_10"]),
				set("Mail", &["Work/Mail_seite1", "Work/Mail_seite2"]),
			]
		);
	}

	#[test]
	fn pages_follow_each_other_in_a_circle() {
		let sets = [set("A", &["1", "2", "3"]), set("B", &["x", "y"])];
		let next = |id, offset| neighbour(&sets, id, offset);
		assert_eq!(next("1", 1).as_deref(), Some("2"));
		assert_eq!(next("3", 1).as_deref(), Some("1"));
		assert_eq!(next("1", -1).as_deref(), Some("3"));
		assert_eq!(next("y", -5).as_deref(), Some("x"));
		assert_eq!(next("other", 1), None);
	}

	#[test]
	fn profiles_are_only_in_one_set_and_have_to_exist() {
		let sets = vec![set("A", &["1", "2", "gone", "2"]), set("B", &["2", "3"]), set("C", &["4", "3"]), set("D", &[])];
		assert_eq!(clean_up(sets, |id| id != "gone"), [set("A", &["1", "2"]), set("C", &["4", "3"])]);
	}
}
