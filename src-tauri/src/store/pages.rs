//! How profiles are shown to the user: what they are called, and which pages they have.
//!
//! The ID of a page is the name of its file. It never changes, so that whatever refers to a page still works after it was renamed or sorted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How the profiles of a device are shown, as it is saved.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedProfiles {
	/// Missing if the profiles were last used with a version that connected pages by their names.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub page_sets: Option<Vec<PageSet>>,
	/// The first pages of the profiles in the order that they are shown in. Missing if nothing was changed yet, which sorts them by name.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub order: Option<Vec<String>>,
	/// What profiles and pages are called, by their IDs. Pages that only have a number are empty.
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	pub names: BTreeMap<String, String>,
	/// The colours that the user has chosen for profiles, by the IDs of their first pages.
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	pub colours: BTreeMap<String, String>,
}

/// Pages that belong together, as they are saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSet {
	pub name: String,
	/// Missing if it was saved by a version that took it from the first page.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub folder: Option<String>,
	/// IDs in the order that the user has chosen.
	pub pages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Page {
	pub id: String,
	/// Empty if the page only has its number.
	pub title: String,
}

impl Page {
	/// A page that only has a number.
	pub fn new(id: &str) -> Self {
		Self {
			id: id.to_owned(),
			title: String::new(),
		}
	}
}

/// A profile as the user sees it, with at least one page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PagedProfile {
	pub folder: String,
	pub name: String,
	pub pages: Vec<Page>,
	/// Missing if the user has not chosen one.
	pub colour: Option<String>,
}

impl PagedProfile {
	pub fn contains(&self, id: &str) -> bool {
		self.pages.iter().any(|page| page.id == id)
	}

	pub fn first(&self) -> &str {
		&self.pages[0].id
	}

	pub fn full_name(&self) -> String {
		join(&self.folder, &self.name)
	}

	/// What a page is called outside of its profile. The first one stands for the whole profile.
	pub fn name_of(&self, id: &str) -> String {
		match self.pages.iter().position(|page| page.id == id) {
			None | Some(0) => self.full_name(),
			Some(index) if self.pages[index].title.is_empty() => format!("{} {}", self.full_name(), index + 1),
			Some(index) => format!("{}, {}", self.full_name(), self.pages[index].title),
		}
	}
}

/// The place of an ID in an order, which is behind all others if it is not mentioned.
fn position(order: &[String], id: &str) -> usize {
	order.iter().position(|other| other == id).unwrap_or(usize::MAX)
}

/// All profiles of a device, in the order that they are shown in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles(pub Vec<PagedProfile>);

impl Profiles {
	/// Names that were not chosen by the user are taken from the IDs.
	pub fn read(ids: &[String], saved: &SavedProfiles) -> Self {
		let SavedProfiles { page_sets, order, names, colours } = saved;
		let mut profiles: Vec<PagedProfile> = vec![];
		let mut used: Vec<&String> = vec![];
		for set in page_sets.iter().flatten() {
			let mut pages = vec![];
			for id in &set.pages {
				// Files can be deleted at any time.
				if ids.contains(id) && !used.contains(&id) {
					used.push(id);
					pages.push(Page {
						id: id.clone(),
						title: names.get(id).cloned().unwrap_or_else(|| own_title(&readable(split(id).1), &set.name)),
					});
				}
			}
			if let Some(first) = pages.first() {
				let folder = set.folder.clone().unwrap_or_else(|| split(&first.id).0.to_owned());
				profiles.push(PagedProfile {
					folder,
					name: set.name.clone(),
					colour: colours.get(&first.id).cloned(),
					pages,
				});
			}
		}
		for id in ids.iter().filter(|id| !used.contains(id)) {
			let (folder, name) = match names.get(id).filter(|name| !name.is_empty()) {
				Some(name) => (split(name).0.to_owned(), split(name).1.to_owned()),
				None => (split(id).0.to_owned(), readable(split(id).1)),
			};
			profiles.push(PagedProfile {
				folder,
				name,
				colour: colours.get(id).cloned(),
				pages: vec![Page::new(id)],
			});
		}
		// Files that were added by something else come last.
		profiles.sort_by_cached_key(|profile| {
			let place = position(order.as_deref().unwrap_or_default(), profile.first());
			(place, !profile.contains("Default"), profile.name.to_lowercase())
		});
		Self(profiles)
	}

	/// The opposite of `read`.
	pub fn write(&self) -> SavedProfiles {
		let mut sets = vec![];
		let mut names = BTreeMap::new();
		for profile in &self.0 {
			if let [page] = &profile.pages[..] {
				let (folder, name) = split(&page.id);
				if (folder, readable(name)) != (&profile.folder, profile.name.clone()) {
					names.insert(page.id.clone(), profile.full_name());
				}
			} else {
				names.extend(profile.pages.iter().map(|page| (page.id.clone(), page.title.clone())));
				sets.push(PageSet {
					name: profile.name.clone(),
					folder: Some(profile.folder.clone()),
					pages: profile.pages.iter().map(|page| page.id.clone()).collect(),
				});
			}
		}
		SavedProfiles {
			page_sets: Some(sets),
			order: Some(self.0.iter().map(|profile| profile.first().to_owned()).collect()),
			names,
			colours: self.0.iter().filter_map(|profile| Some((profile.first().to_owned(), profile.colour.clone()?))).collect(),
		}
	}

	pub fn containing(&self, id: &str) -> Option<&PagedProfile> {
		self.0.iter().find(|profile| profile.contains(id))
	}

	fn index(&self, id: &str) -> Result<usize, anyhow::Error> {
		self.0.iter().position(|profile| profile.contains(id)).ok_or_else(|| anyhow::anyhow!("there is no profile {id}"))
	}

	pub fn named(&self, folder: &str, name: &str) -> Option<&PagedProfile> {
		self.index_named(folder, name).map(|index| &self.0[index])
	}

	fn index_named(&self, folder: &str, name: &str) -> Option<usize> {
		let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
		self.0.iter().position(|profile| same(&profile.folder, folder) && same(&profile.name, name))
	}

	/// Finds a page by its ID, or by what it is called, as names can be typed into scripts and settings of plugins.
	pub fn find(&self, text: &str) -> Option<&str> {
		let pages = || self.0.iter().flat_map(|profile| profile.pages.iter().map(move |page| (profile, page.id.as_str())));
		pages()
			.find(|(_, id)| *id == text)
			.or_else(|| pages().find(|(profile, id)| profile.name_of(id) == text))
			.map(|(_, id)| id)
	}

	/// The page that is a number of pages after another one. The first page follows the last one.
	pub fn neighbour(&self, current: &str, offset: i32) -> Option<&str> {
		let pages = &self.containing(current)?.pages;
		let index = pages.iter().position(|page| page.id == current)?;
		let other = (index as i32 + offset).rem_euclid(pages.len() as i32) as usize;
		(other != index).then(|| pages[other].id.as_str())
	}

	/// Makes a name that no profile has yet.
	fn free_name(&self, folder: &str, name: &str) -> String {
		(1..)
			.map(|number| if number == 1 { name.to_owned() } else { format!("{name} {number}") })
			.find(|name| self.named(folder, name).is_none())
			.unwrap()
	}

	pub fn add(&mut self, full_name: &str, pages: Vec<Page>) -> Result<(), anyhow::Error> {
		let (folder, name) = parse_name(full_name)?;
		if self.named(&folder, &name).is_some() {
			anyhow::bail!("there already is a profile called {full_name}");
		}
		self.0.push(PagedProfile { folder, name, pages, colour: None });
		Ok(())
	}

	/// Adds the copy of a profile behind it. Its name gets a number if it is taken.
	pub fn add_copy(&mut self, id: &str, full_name: &str, pages: Vec<Page>) -> Result<(), anyhow::Error> {
		let index = self.index(id)?;
		let (folder, name) = parse_name(full_name)?;
		let name = self.free_name(&folder, &name);
		let colour = self.0[index].colour.clone();
		self.0.insert(index + 1, PagedProfile { folder, name, pages, colour });
		Ok(())
	}

	pub fn rename(&mut self, id: &str, full_name: &str) -> Result<(), anyhow::Error> {
		let (folder, name) = parse_name(full_name)?;
		let index = self.index(id)?;
		if self.index_named(&folder, &name).is_some_and(|other| other != index) {
			anyhow::bail!("there already is a profile called {full_name}");
		}
		self.0[index].folder = folder;
		self.0[index].name = name;
		Ok(())
	}

	pub fn set_title(&mut self, id: &str, title: &str) -> Result<(), anyhow::Error> {
		let index = self.index(id)?;
		let profile = &mut self.0[index];
		let title = own_title(title.trim(), &profile.name);
		profile.pages.iter_mut().filter(|page| page.id == id).for_each(|page| page.title = title.clone());
		Ok(())
	}

	pub fn set_colour(&mut self, id: &str, colour: &str) -> Result<(), anyhow::Error> {
		let index = self.index(id)?;
		self.0[index].colour = Some(colour.to_owned());
		Ok(())
	}

	/// Sorts the pages of a profile. Those that are not mentioned stay behind the others.
	pub fn sort_pages(&mut self, order: &[String]) -> Result<(), anyhow::Error> {
		let Some(first) = order.first() else { return Ok(()) };
		let index = self.index(first)?;
		self.0[index].pages.sort_by_key(|page| position(order, &page.id));
		Ok(())
	}

	/// Sorts profiles by the IDs of their first pages. Those that are not mentioned stay behind the others, which only matters within a folder.
	pub fn sort(&mut self, order: &[String]) {
		self.0.sort_by_key(|profile| position(order, profile.first()));
	}

	pub fn add_page(&mut self, id: &str, new_id: &str) -> Result<(), anyhow::Error> {
		let index = self.index(id)?;
		self.0[index].pages.push(Page::new(new_id));
		Ok(())
	}

	/// Adds the pages of another profile. They keep its name.
	pub fn connect(&mut self, id: &str, other: &str) -> Result<(), anyhow::Error> {
		let other = self.index(other)?;
		if self.0[other].contains(id) {
			return Ok(());
		}
		let other = self.0.remove(other);
		let index = self.index(id)?;
		let profile = &mut self.0[index];
		profile.pages.extend(other.pages.into_iter().map(|page| Page {
			title: if page.title.is_empty() { own_title(&other.name, &profile.name) } else { page.title },
			id: page.id,
		}));
		Ok(())
	}

	/// Makes a page a profile of its own, behind the one that it was in.
	pub fn disconnect(&mut self, id: &str) -> Result<(), anyhow::Error> {
		let index = self.index(id)?;
		let profile = &mut self.0[index];
		if profile.pages.len() < 2 {
			return Ok(());
		}
		let position = profile.pages.iter().position(|page| page.id == id).unwrap();
		let mut page = profile.pages.remove(position);
		let (folder, name) = (profile.folder.clone(), profile.name.clone());
		let title = std::mem::take(&mut page.title);

		let own = if !title.is_empty() {
			title
		} else if let [rest] = &mut profile.pages[..]
			&& !rest.title.is_empty()
		{
			// The page that is left was another profile before it was connected.
			let rest_name = std::mem::take(&mut rest.title);
			self.0[index].name = String::new();
			let rest_name = self.free_name(&folder, &rest_name);
			self.0[index].name = rest_name;
			name
		} else {
			format!("{name} {}", position + 1)
		};
		if let [rest] = &mut self.0[index].pages[..] {
			rest.title.clear();
		}
		let name = self.free_name(&folder, &own);
		let own = PagedProfile {
			folder,
			name,
			pages: vec![page],
			colour: None,
		};
		self.0.insert(index + 1, own);
		Ok(())
	}

	pub fn remove(&mut self, id: &str) {
		for profile in &mut self.0 {
			profile.pages.retain(|page| page.id != id);
			if let [rest] = &mut profile.pages[..] {
				rest.title.clear();
			}
		}
		self.0.retain(|profile| !profile.pages.is_empty());
	}

	/// The first pages that have been replaced, as whatever opens a profile opens its first page. Profiles are recognised by their names.
	pub fn replaced_first_pages(&self, after: &Self) -> Vec<(String, String)> {
		self.0
			.iter()
			.filter_map(|old| {
				let new = after.named(&old.folder, &old.name)?;
				(new.first() != old.first()).then(|| (old.first().to_owned(), new.first().to_owned()))
			})
			.collect()
	}
}

/// Splits a name such as "Work/Mail" into the folder and the name.
pub fn split(name: &str) -> (&str, &str) {
	name.split_once('/').unwrap_or(("", name))
}

fn join(folder: &str, name: &str) -> String {
	if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}

fn parse_name(text: &str) -> Result<(String, String), anyhow::Error> {
	let (folder, name) = split(text);
	let (folder, name) = (folder.trim(), name.trim());
	if name.is_empty() || name.contains('/') || (text.contains('/') && folder.is_empty()) || text.chars().any(char::is_control) {
		anyhow::bail!("\"{text}\" is not a valid name for a profile");
	}
	Ok((folder.to_owned(), name.to_owned()))
}

/// Makes an ID for a new page that is similar to its name.
pub fn new_id(full_name: &str, taken: &[String]) -> String {
	// Dots separate the parts of a context, and other characters are not possible in the names of files on every system.
	let clean = |text: &str| {
		text.chars()
			.filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' '))
			.collect::<String>()
			.split_whitespace()
			.collect::<Vec<_>>()
			.join(" ")
	};
	let (folder, name) = split(full_name);
	let (folder, name) = (clean(folder), clean(name));
	let name = if name.is_empty() { "Profile" } else { &name };
	(1..)
		.map(|number| join(&folder, &if number == 1 { name.to_owned() } else { format!("{name} {number}") }))
		// Files that only differ in upper and lower case are the same on some systems.
		.find(|id| !taken.iter().any(|other| other.eq_ignore_ascii_case(id)))
		.unwrap()
}

/// The title of a page, unless it only says which page of the profile it is. That would be wrong as soon as the pages are sorted.
fn own_title(title: &str, profile: &str) -> String {
	let is_same = |text: &str| text.to_lowercase() == profile.to_lowercase();
	let without_number = title.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
	let is_numbered = without_number.len() < title.len() && {
		let lower = without_number.to_lowercase();
		let word = ["page", "seite"].into_iter().find_map(|word| lower.strip_suffix(word)).map(str::trim_end);
		is_same(without_number) || without_number.is_empty() || word.is_some_and(|rest| rest.is_empty() || is_same(rest))
	};
	if is_numbered || is_same(title) { String::new() } else { title.to_owned() }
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
				folder: None,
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
			folder: None,
			pages: pages.iter().map(|id| id.to_string()).collect(),
		}
	}

	fn read(ids: &[&str], sets: &[PageSet]) -> Profiles {
		let saved = SavedProfiles {
			page_sets: Some(sets.to_vec()),
			..Default::default()
		};
		Profiles::read(&ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(), &saved)
	}

	/// Lists profiles such as "GIFs: GIFs 1, GIFs 2=Cats".
	fn list(profiles: &Profiles) -> Vec<String> {
		let page = |page: &Page| if page.title.is_empty() { page.id.clone() } else { format!("{}={}", page.id, page.title) };
		let mut list: Vec<_> = profiles
			.0
			.iter()
			.map(|profile| format!("{}: {}", profile.full_name(), profile.pages.iter().map(page).collect::<Vec<_>>().join(", ")))
			.collect();
		list.sort();
		// Nothing may be lost when it is saved.
		let ids: Vec<_> = profiles.0.iter().flat_map(|profile| &profile.pages).map(|page| page.id.clone()).collect();
		assert_eq!(Profiles::read(&ids, &profiles.write()), *profiles);
		list
	}

	fn gifs() -> Profiles {
		read(&["Default", "GIFs 1", "GIFs 2", "GIFs 3"], &[set("GIFs", &["GIFs 1", "GIFs 2", "GIFs 3"])])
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
		let profiles = gifs();
		assert_eq!(profiles.neighbour("GIFs 1", 1), Some("GIFs 2"));
		assert_eq!(profiles.neighbour("GIFs 3", 1), Some("GIFs 1"));
		assert_eq!(profiles.neighbour("GIFs 1", -4), Some("GIFs 3"));
		assert_eq!(profiles.neighbour("Default", 1), None);
		assert_eq!(profiles.neighbour("other", 1), None);
	}

	#[test]
	fn numbers_in_names_of_pages_are_not_used() {
		let sets = [set("Steam", &["Steam_Page_1", "steam 7", "Friends", "gone", "Friends"]), set("Work", &["Friends", "Work/Seite 2"])];
		let profiles = read(&["Default", "Steam_Page_1", "steam 7", "Friends", "Work/Seite 2", "Work/big_list"], &sets);
		assert_eq!(
			list(&profiles),
			[
				"Default: Default",
				"Steam: Steam_Page_1, steam 7, Friends=Friends",
				"Work/Big list: Work/big_list",
				"Work/Work: Work/Seite 2"
			]
		);
		assert_eq!(own_title("Area 51", "GIFs"), "Area 51");
		assert_eq!(own_title("Area 51", "Area 51"), "");
		assert_eq!(own_title("2", "GIFs"), "");
		assert_eq!(own_title("Homepage 2", "GIFs"), "Homepage 2");
		assert_eq!(own_title("Übersicht", "GIFs"), "Übersicht");
	}

	#[test]
	fn renaming_only_changes_the_name() {
		let mut profiles = gifs();
		profiles.set_title("GIFs 2", "Cats").unwrap();
		profiles.rename("GIFs 3", "Fun/Bilder für später").unwrap();
		assert_eq!(list(&profiles), ["Default: Default", "Fun/Bilder für später: GIFs 1, GIFs 2=Cats, GIFs 3"]);
		// Its pages only had numbers, whatever the profile is called now.
		profiles.set_title("GIFs 3", "bilder für später 1").unwrap();
		profiles.rename("Default", "Start").unwrap();
		assert_eq!(list(&profiles), ["Fun/Bilder für später: GIFs 1, GIFs 2=Cats, GIFs 3", "Start: Default"]);

		assert!(profiles.rename("Default", "fun/bilder FÜR später").is_err());
		profiles.rename("Default", "start").unwrap();
		for name in ["", " ", "/a", "a/", "a/b/c", "a\nb"] {
			assert!(profiles.rename("Default", name).is_err(), "{name}");
		}
		assert_eq!(profiles.find("Default"), Some("Default"));
		assert_eq!(profiles.find("start"), Some("Default"));
		assert_eq!(profiles.find("Fun/Bilder für später"), Some("GIFs 1"));
		assert_eq!(profiles.find("Fun/Bilder für später 3"), Some("GIFs 3"));
		assert_eq!(profiles.find("Fun/Bilder für später, Cats"), Some("GIFs 2"));
		assert_eq!(profiles.find("GIFs"), None);
	}

	#[test]
	fn what_opens_a_profile_opens_its_first_page() {
		let before = gifs();
		let replaced = |change: &dyn Fn(&mut Profiles)| {
			let mut after = before.clone();
			change(&mut after);
			before.replaced_first_pages(&after)
		};
		let third = [("GIFs 1".to_owned(), "GIFs 3".to_owned())];
		let second = [("GIFs 1".to_owned(), "GIFs 2".to_owned())];
		assert_eq!(replaced(&|profiles| profiles.sort_pages(&["GIFs 3".to_owned(), "GIFs 1".to_owned()]).unwrap()), third);
		assert_eq!(replaced(&|profiles| profiles.sort_pages(&["GIFs 1".to_owned(), "GIFs 3".to_owned()]).unwrap()), []);
		assert_eq!(replaced(&|profiles| profiles.remove("GIFs 1")), second);
		assert_eq!(replaced(&|profiles| profiles.disconnect("GIFs 1").unwrap()), second);
		assert_eq!(replaced(&|profiles| profiles.rename("GIFs 1", "Other").unwrap()), []);
		assert_eq!(replaced(&|profiles| profiles.connect("Default", "GIFs 1").unwrap()), []);
	}

	#[test]
	fn profiles_keep_their_names_when_they_are_connected() {
		let mut profiles = read(
			&["Steam", "Steam 2", "Friends", "GIFs", "GIFs 2"],
			&[set("Steam", &["Steam", "Steam 2"]), set("GIFs", &["GIFs", "GIFs 2"])],
		);
		profiles.connect("Steam", "Friends").unwrap();
		assert_eq!(list(&profiles), ["GIFs: GIFs, GIFs 2", "Steam: Steam, Steam 2, Friends=Friends"]);
		profiles.connect("Steam 2", "GIFs 2").unwrap();
		profiles.connect("Steam 2", "GIFs 2").unwrap();
		assert_eq!(list(&profiles), ["Steam: Steam, Steam 2, Friends=Friends, GIFs=GIFs, GIFs 2=GIFs"]);

		profiles.disconnect("GIFs").unwrap();
		profiles.disconnect("GIFs 2").unwrap();
		profiles.disconnect("Steam 2").unwrap();
		assert_eq!(list(&profiles), ["GIFs 2: GIFs 2", "GIFs: GIFs", "Steam 2: Steam 2", "Steam: Steam, Friends=Friends"]);
		// Either of the last two can be disconnected.
		let mut other = profiles.clone();
		profiles.disconnect("Steam").unwrap();
		other.disconnect("Friends").unwrap();
		profiles.disconnect("Steam").unwrap();
		assert_eq!(list(&profiles), list(&other));
		assert_eq!(list(&other)[0], "Friends: Friends");
		assert!(list(&other).contains(&"Steam: Steam".to_owned()));
	}

	#[test]
	fn a_profile_stays_when_pages_are_deleted() {
		let mut profiles = gifs();
		profiles.set_title("GIFs 3", "Cats").unwrap();
		profiles.remove("GIFs 1");
		profiles.remove("GIFs 2");
		assert_eq!(list(&profiles), ["Default: Default", "GIFs: GIFs 3"]);
		profiles.remove("GIFs 3");
		assert_eq!(list(&profiles), ["Default: Default"]);
	}

	#[test]
	fn names_and_ids_are_not_used_twice() {
		let mut profiles = gifs();
		let ids: Vec<_> = ["Default", "GIFs 1", "gifs 2", "Work/Mail"].map(str::to_owned).to_vec();
		assert_eq!(new_id("GIFs", &ids), "GIFs");
		assert_eq!(new_id("default", &ids), "default 2");
		assert_eq!(new_id("Work/Mail", &ids), "Work/Mail 2");
		assert_eq!(new_id("Über: uns. v2", &ids), "ber uns v2");
		assert_eq!(new_id("日本", &ids), "Profile");

		let page = |id: &str| vec![Page::new(id)];
		assert!(profiles.add("gifs", page("x")).is_err());
		profiles.add_copy("GIFs 1", "GIFs", page("x")).unwrap();
		assert_eq!(profiles.containing("x").unwrap().name, "GIFs 2");
	}

	#[test]
	fn profiles_are_sorted_by_name_until_they_are_sorted_by_the_user() {
		let names = |profiles: &Profiles| profiles.0.iter().map(|profile| profile.name.clone()).collect::<Vec<_>>().join(", ");
		let mut profiles = read(&["music", "GIFs", "GIFs 2", "Zoo", "Default"], &[set("GIFs", &["GIFs", "GIFs 2"])]);
		assert_eq!(names(&profiles), "Default, GIFs, Music, Zoo");
		profiles.sort(&["Zoo", "Default", "GIFs", "music"].map(str::to_owned));
		profiles.sort_pages(&["GIFs 2", "GIFs"].map(str::to_owned)).unwrap();
		profiles.rename("Zoo", "Animals").unwrap();
		profiles.disconnect("GIFs").unwrap();
		profiles.add_copy("Default", "Default copy", vec![Page::new("Copy")]).unwrap();
		profiles.add("Audio", vec![Page::new("Audio")]).unwrap();
		assert_eq!(names(&profiles), "Animals, Default, Default copy, GIFs, GIFs 2, Music, Audio");
		list(&profiles);
	}

	#[test]
	fn colours_belong_to_the_whole_profile() {
		let mut profiles = gifs();
		profiles.set_colour("GIFs 2", "green").unwrap();
		let colour = |profiles: &Profiles, id: &str| profiles.containing(id).unwrap().colour.clone();
		profiles.sort_pages(&["GIFs 3", "GIFs 1", "GIFs 2"].map(str::to_owned)).unwrap();
		assert_eq!(profiles.write().colours, [("GIFs 3".to_owned(), "green".to_owned())].into());
		profiles.remove("GIFs 3");
		profiles.disconnect("GIFs 1").unwrap();
		list(&profiles);
		assert_eq!((colour(&profiles, "GIFs 2").as_deref(), colour(&profiles, "GIFs 1")), (Some("green"), None));
	}
}
