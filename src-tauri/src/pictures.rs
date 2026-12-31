//! The files of the pictures that the user has chosen for keys.
//!
//! Each of them belongs to a single instance and is stored in the directory for its images. The name contains a hash, so a file
//! is written once, never changes, and is never mistaken for the one it replaces.

use crate::shared::{ActionContext, ActionInstance, Profile, config_dir, copy_dir};

use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context as _, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Part of the names of animations, which have a still picture of the same name next to them.
const ANIMATION: &str = "-animation-";
const PICTURE: &str = "-user-";

/// The directory for the images of an instance.
pub fn directory(context: &ActionContext) -> PathBuf {
	config_dir()
		.join("images")
		.join(&context.device)
		.join(&context.profile)
		.join(format!("{}.{}.{}", context.controller, context.position, context.index))
}

/// The directory for files that do not belong to an instance yet. It is next to the others, so that they can be moved.
fn temporary_directory() -> PathBuf {
	config_dir().join("images").join(".temporary")
}

/// A new directory for files that do not belong to an instance yet.
fn new_temporary_directory(temporary: &Path) -> Result<PathBuf> {
	static NEXT: AtomicU32 = AtomicU32::new(0);
	let directory = temporary.join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
	fs::create_dir_all(&directory)?;
	Ok(directory)
}

/// Remove what was left behind if the app has not been closed properly.
pub fn clean_up() {
	let _ = fs::remove_dir_all(temporary_directory());
}

/// Whether a picture is an animation that was converted.
pub fn is_animation(picture: &str) -> bool {
	let name = Path::new(picture).file_name().unwrap_or_default().to_string_lossy();
	name.contains(ANIMATION) && name.ends_with(".webp")
}

/// The still picture that belongs to an animation.
fn still_path(animation: &Path) -> Option<PathBuf> {
	is_animation(animation.to_str()?).then(|| animation.with_extension("png"))
}

/// Whether two pictures are known to be the same without reading them.
pub fn is_same_file(a: &str, b: &str) -> bool {
	let name = |path| Path::new(path).file_name().filter(|name| [ANIMATION, PICTURE].iter().any(|kind| name.to_string_lossy().contains(kind)));
	name(a).is_some() && name(a) == name(b)
}

/// Write a file, unless it has the same contents already.
pub fn write_if_changed(path: &Path, data: &[u8]) -> std::io::Result<()> {
	let is_same = fs::metadata(path).is_ok_and(|metadata| metadata.len() == data.len() as u64) && fs::read(path).is_ok_and(|current| current == data);
	if is_same { Ok(()) } else { fs::write(path, data) }
}

/// Move a file and replace the destination, if there is one that is not the same.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
	// Files with a hash in their name never differ, and the existing one may be in use.
	if to.exists() {
		let _ = fs::remove_file(from);
		return Ok(());
	}
	if let Some(parent) = to.parent() {
		fs::create_dir_all(parent)?;
	}
	fs::rename(from, to)
}

/// Move a directory, even if one of its files is in use, which prevents it from being renamed on Windows.
pub fn move_directory(from: &Path, to: &Path) -> std::io::Result<()> {
	if fs::rename(from, to).is_err() {
		copy_dir(from, to)?;
		if let Err(error) = fs::remove_dir_all(from) {
			log::warn!("Failed to remove images that were moved: {error}");
		}
	}
	Ok(())
}

pub fn decode_data_url(url: &str) -> Result<Vec<u8>> {
	Ok(STANDARD.decode(url.split_once(";base64,").context("the data URL has no base64")?.1)?)
}

/// Convert an animated picture to files that do not belong to an instance yet. Returns nothing if it does not move.
pub fn import_animation(source: &[u8], state: usize) -> Result<Option<PathBuf>> {
	import_animation_in(&temporary_directory(), source, state)
}

fn import_animation_in(temporary: &Path, source: &[u8], state: usize) -> Result<Option<PathBuf>> {
	let directory = new_temporary_directory(temporary)?;
	let import = || {
		let unnamed = directory.join("unnamed");
		let file = File::create(&unnamed)?;
		let Some(animation) = crate::animated_pictures::convert(source, BufWriter::new(&file))? else {
			return Ok(None);
		};
		file.sync_data()?;
		drop(file);
		let path = directory.join(format!("{state}{ANIMATION}{:016x}.webp", animation.hash));
		animation.first_frame.save_with_format(path.with_extension("png"), image::ImageFormat::Png)?;
		fs::rename(unnamed, &path)?;
		Ok(Some(path))
	};
	let result = import();
	if !matches!(result, Ok(Some(_))) {
		let _ = fs::remove_dir_all(directory);
	}
	result
}

/// Remove a picture that does not belong to an instance yet, as it is not needed after all.
pub fn discard(picture: &Path) {
	if let Some(directory) = picture.parent().filter(|directory| directory.starts_with(temporary_directory())) {
		let _ = fs::remove_dir_all(directory);
	}
}

/// Whether a picture is meant to be a file of an instance that does not exist.
pub fn is_missing(context: &ActionContext, picture: &str) -> bool {
	Path::new(picture).starts_with(directory(context)) && !Path::new(picture).exists()
}

/// Write a picture that does not move to a file that does not belong to an instance yet.
fn import_picture(temporary: &Path, source: &[u8], state: usize, extension: &str) -> Result<PathBuf> {
	let mut hasher = DefaultHasher::new();
	source.hash(&mut hasher);
	let path = new_temporary_directory(temporary)?.join(format!("{state}{PICTURE}{:016x}.{extension}", hasher.finish()));
	let mut file = File::create(&path)?;
	file.write_all(source)?;
	file.sync_data()?;
	Ok(path)
}

/// Move the files of pictures that do not belong to an instance yet to it, and write those that have no file.
pub fn store(instance: &mut ActionInstance) {
	store_in(&directory(&instance.context), &temporary_directory(), instance);
	for child in instance.children.iter_mut().flatten() {
		store(child);
	}
}

fn store_in(directory: &Path, temporary: &Path, instance: &mut ActionInstance) {
	for (index, state) in instance.states.iter_mut().enumerate() {
		let Some(image) = &mut state.image_override else { continue };
		let imported = if let Some(extension) = crate::store::data_url_extension(image)
			&& image.contains(";base64,")
			// An empty picture has a special meaning.
			&& image.trim() != "data:"
		{
			let import = |image: &str| {
				let data = decode_data_url(image)?;
				if ["gif", "webp", "apng"].contains(&extension)
					&& let Ok(Some(animation)) = import_animation_in(temporary, &data, index)
				{
					return Ok(animation);
				}
				import_picture(temporary, &data, index, extension)
			};
			import(image)
		} else if Path::new(&*image).starts_with(temporary) {
			Ok(PathBuf::from(&*image))
		} else {
			continue;
		};
		let stored = imported.and_then(|from: PathBuf| {
			let to = directory.join(from.file_name().context("the picture has no name")?);
			if let Some((from, to)) = still_path(&from).zip(still_path(&to)) {
				move_file(&from, &to)?;
			}
			move_file(&from, &to)?;
			if let Some(parent) = from.parent() {
				// This is safe as `remove_dir` errors if the directory is not empty.
				let _ = fs::remove_dir(parent);
			}
			Ok(to)
		});
		match stored {
			Ok(path) => *image = path.to_string_lossy().into_owned(),
			Err(error) => log::warn!("Failed to store a picture: {error}"),
		}
	}
}

pub fn store_all(profile: &mut Profile) {
	for instance in profile.keys.iter_mut().chain(&mut profile.sliders).chain(&mut profile.infobars).flatten() {
		store(instance);
	}
}

/// Remove files of pictures that an instance does not use any more. Its profile has to be saved first, so that it never refers to missing files.
pub fn remove_unused(instance: &ActionInstance) {
	remove_unused_in(&directory(&instance.context), instance);
}

fn remove_unused_in(directory: &Path, instance: &ActionInstance) {
	let mut used = vec![];
	for image in instance.states.iter().filter_map(|state| state.image_override.as_ref()) {
		used.extend(still_path(Path::new(image)));
		used.push(PathBuf::from(image));
	}
	for file in fs::read_dir(directory).into_iter().flatten().flatten() {
		let name = file.file_name();
		let name = name.to_string_lossy();
		let kind = name.trim_start_matches(|character: char| character.is_ascii_digit());
		// Files from before hashes were used are only called "-user".
		if kind.len() < name.len() && (kind.starts_with("-user") || kind.starts_with(ANIMATION)) && !used.contains(&file.path()) {
			let _ = fs::remove_file(file.path());
		}
	}
}

/// Copy the pictures of an instance to files that do not belong to one yet, so that it can be used after they were removed.
/// They belong to the first instance that is stored with them.
pub fn detach(instance: &mut ActionInstance) {
	detach_from(&directory(&instance.context), &temporary_directory(), instance);
	for child in instance.children.iter_mut().flatten() {
		detach(child);
	}
}

fn detach_from(directory: &Path, temporary: &Path, instance: &mut ActionInstance) {
	for state in &mut instance.states {
		let Some(image) = &mut state.image_override else { continue };
		let from = Path::new(&*image);
		if !from.starts_with(directory) {
			continue;
		}
		let copy = || {
			let to = new_temporary_directory(temporary)?.join(from.file_name().context("the picture has no name")?);
			if let Some((from, to)) = still_path(from).zip(still_path(&to)) {
				fs::copy(from, to)?;
			}
			fs::copy(from, &to)?;
			anyhow::Ok(to)
		};
		match copy() {
			Ok(path) => *image = path.to_string_lossy().into_owned(),
			Err(error) => log::warn!("Failed to copy a picture: {error}"),
		}
	}
}

/// Change the context of an instance without its children, and copy the images that belong to it.
pub fn relocate(instance: &mut ActionInstance, context: ActionContext) {
	let from = directory(&instance.context);
	instance.context = context;
	let to = directory(&instance.context);
	if from == to {
		return;
	}
	if from.exists()
		&& let Err(error) = copy_dir(&from, &to)
	{
		log::warn!("Failed to copy images: {error}");
	}
	let relocate = |image: &mut String| {
		if let Ok(file) = Path::new(&*image).strip_prefix(&from) {
			*image = to.join(file).to_string_lossy().into_owned();
		}
	};
	for state in &mut instance.states {
		relocate(&mut state.image);
		state.image_override.as_mut().map(relocate);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::animated_pictures::tests::{BLUE, RED, gif};
	use crate::shared::{Action, ActionState};

	/// Directories for the images of two instances and for temporary files, which are removed at the end of a test.
	struct Images(PathBuf);

	impl Images {
		fn new(name: &str) -> Self {
			let directory = std::env::temp_dir().join(format!("opendeck-test-{}-{name}", std::process::id()));
			let _ = fs::remove_dir_all(&directory);
			fs::create_dir_all(&directory).unwrap();
			Self(directory)
		}
		fn a(&self) -> PathBuf {
			self.0.join("Keypad.0.0")
		}
		fn b(&self) -> PathBuf {
			self.0.join("Keypad.1.0")
		}
		fn temporary(&self) -> PathBuf {
			self.0.join(".temporary")
		}
		fn store(&self, instance: &mut ActionInstance) {
			store_in(&self.a(), &self.temporary(), instance);
		}
	}

	impl Drop for Images {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}

	fn files(directory: &Path) -> Vec<String> {
		let mut files = fs::read_dir(directory)
			.into_iter()
			.flatten()
			.flatten()
			.map(|file| file.file_name().into_string().unwrap())
			.collect::<Vec<_>>();
		files.sort();
		files
	}

	fn data_url(kind: &str, data: &[u8]) -> String {
		format!("data:image/{kind};base64,{}", STANDARD.encode(data))
	}

	fn animation(delay: u64) -> String {
		data_url("gif", &gif(8, 8, &[(RED, delay), (BLUE, delay)]))
	}

	fn instance(images: &[Option<String>]) -> ActionInstance {
		let states = images.iter().map(|image| ActionState {
			image_override: image.clone(),
			..Default::default()
		});
		ActionInstance {
			action: serde_json::from_value::<Action>(serde_json::json!({ "Name": "", "UUID": "", "States": [] })).unwrap(),
			context: serde_json::from_str("\"xx-1.Default.Keypad.0.0\"").unwrap(),
			states: states.collect(),
			current_state: 0,
			settings: serde_json::Value::Null,
			children: None,
		}
	}

	fn picture(instance: &ActionInstance, state: usize) -> PathBuf {
		PathBuf::from(instance.states[state].image_override.as_ref().unwrap())
	}

	#[test]
	fn pictures_are_written_once() {
		let images = Images::new("once");
		let mut instance = instance(&[Some(data_url("png", b"still")), Some(animation(100)), None]);
		images.store(&mut instance);

		let stored = files(&images.a());
		assert_eq!(stored.len(), 3, "{stored:?}");
		assert!(stored[0].starts_with("0-user-") && stored[0].ends_with(".png"));
		assert!(stored[1].starts_with("1-animation-") && stored[1].ends_with(".png"));
		assert!(stored[2].starts_with("1-animation-") && stored[2].ends_with(".webp"));
		assert_eq!(fs::read(picture(&instance, 0)).unwrap(), b"still");
		assert!(image::open(still_path(&picture(&instance, 1)).unwrap()).is_ok());
		assert!(files(&images.temporary()).is_empty());

		// Nothing is written when the profile is saved again, even if the window still has the original.
		let written = fs::metadata(picture(&instance, 1)).unwrap().modified().unwrap();
		std::thread::sleep(std::time::Duration::from_millis(20));
		instance.states[0].image_override = Some(data_url("png", b"still"));
		for _ in 0..2 {
			images.store(&mut instance);
		}
		assert_eq!(files(&images.a()), stored);
		assert_eq!(fs::metadata(picture(&instance, 1)).unwrap().modified().unwrap(), written);
		assert!(files(&images.temporary()).is_empty());
	}

	#[test]
	fn replaced_pictures_are_removed() {
		let images = Images::new("replaced");
		let mut instance = instance(&[Some(animation(100)), Some(data_url("png", b"kept"))]);
		images.store(&mut instance);
		// These are from earlier versions, and from a plugin.
		for name in ["0-user.gif", "1-user.png", "0.png"] {
			fs::write(images.a().join(name), b"").unwrap();
		}
		let old = picture(&instance, 0);
		instance.states[0].image_override = Some(animation(200));
		images.store(&mut instance);
		assert_ne!(picture(&instance, 0), old);
		assert!(old.exists(), "it may only be removed once the profile is saved");

		remove_unused_in(&images.a(), &instance);
		let left = files(&images.a());
		assert_eq!(left.len(), 4, "{left:?}");
		assert!(left.contains(&"0.png".to_owned()));
		assert!(picture(&instance, 0).exists() && still_path(&picture(&instance, 0)).unwrap().exists() && picture(&instance, 1).exists());
	}

	#[test]
	fn detached_pictures_outlive_their_instance() {
		let images = Images::new("detached");
		let mut old = instance(&[Some(animation(100)), Some(data_url("png", b"still"))]);
		images.store(&mut old);
		let animation = fs::read(picture(&old, 0)).unwrap();

		detach_from(&images.a(), &images.temporary(), &mut old);
		fs::remove_dir_all(images.a()).unwrap();
		store_in(&images.b(), &images.temporary(), &mut old);
		assert!(picture(&old, 0).starts_with(images.b()));
		assert_eq!(fs::read(picture(&old, 0)).unwrap(), animation);
		assert_eq!(fs::read(picture(&old, 1)).unwrap(), b"still");
		assert_eq!(files(&images.b()).len(), 3);
		assert!(files(&images.temporary()).is_empty());
	}

	#[test]
	fn damaged_animations_leave_nothing_behind() {
		let images = Images::new("damaged");
		assert!(import_animation_in(&images.temporary(), b"GIF89a", 0).is_err());
		assert!(import_animation_in(&images.temporary(), &gif(8, 8, &[(RED, 100)]), 0).unwrap().is_none());
		assert!(files(&images.temporary()).is_empty());
	}

	#[test]
	fn directories_are_moved() {
		let images = Images::new("moved");
		fs::create_dir_all(images.a()).unwrap();
		fs::write(images.a().join("0.png"), b"picture").unwrap();
		move_directory(&images.a(), &images.b()).unwrap();
		assert_eq!(fs::read(images.b().join("0.png")).unwrap(), b"picture");
		assert!(!images.a().exists());
	}

	/// Renaming the directory of an open file fails on Windows.
	#[test]
	fn directories_are_moved_while_a_file_is_in_use() {
		let images = Images::new("in-use");
		fs::create_dir_all(images.a()).unwrap();
		fs::write(images.a().join("0.png"), b"picture").unwrap();
		let open = File::open(images.a().join("0.png")).unwrap();
		move_directory(&images.a(), &images.b()).unwrap();
		assert_eq!(fs::read(images.b().join("0.png")).unwrap(), b"picture");
		drop(open);
	}

	#[test]
	fn files_are_only_written_if_they_change() {
		let images = Images::new("changed");
		let path = images.0.join("0.png");
		write_if_changed(&path, b"one").unwrap();
		let written = fs::metadata(&path).unwrap().modified().unwrap();
		std::thread::sleep(std::time::Duration::from_millis(20));
		write_if_changed(&path, b"one").unwrap();
		assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), written);
		write_if_changed(&path, b"two").unwrap();
		assert_eq!(fs::read(&path).unwrap(), b"two");
	}
}
