//! The genres of songs: every genre a tag names reaches the list, in every format, and also when the
//! file is read later in the background.

#[path = "writepath_support.rs"]
mod support;

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{ItemKey, ItemValue, TagItem};
use soundhood_core::api::Core;
use soundhood_core::genres::{listed_genres, SongNames};
use soundhood_core::index::FillCursor;
use soundhood_core::model::Platform;
use soundhood_core::{fs, tags, Track};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime};
use support::*;

/// Opens the library with its app data in `app`, deletes into the app bin of the temp library.
fn open(root: &Path, app: &Path, legacy: Option<&Path>) -> Core {
  let (mut core, _) = Core::open(root, app, legacy).unwrap();
  core.lib.platform = Platform::Android;
  core
}

fn genres_by_rel(core: &Core, tracks: &[Track]) -> HashMap<String, Vec<String>> {
  tracks
    .iter()
    .map(|t| (core.rel(Path::new(&t.path)).unwrap().to_string(), t.genres.clone()))
    .collect()
}

/// Writes the genre values `values` into the file's tag, each as a value of its own.
fn set_genres(abs: &Path, values: &[&str]) {
  let mut file = lofty::read_from_path(abs).unwrap();
  let tag = file.primary_tag_mut().unwrap();
  tag.remove_key(ItemKey::Genre);
  for v in values {
    tag.push(TagItem::new(ItemKey::Genre, ItemValue::Text(v.to_string())));
  }
  file.save_to_path(abs, WriteOptions::default()).unwrap();
}

/// The pre-rebuild JSON tag cache of these files, as the owner's first version left it: title, artist,
/// length and stamp.
fn write_legacy_cache(root: &Path, cache: &Path, tracks: &[Track]) {
  let fnv = |s: &str| {
    s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
      (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
  };
  std::fs::create_dir_all(cache).unwrap();
  let mut legacy = serde_json::Map::new();
  for t in tracks {
    let (mtime, size) = fs::stamp(Path::new(&t.path)).unwrap();
    legacy.insert(
      t.path.clone(),
      serde_json::json!({"mtime": mtime, "size": size, "title": t.title, "artist": t.artist,
        "duration_secs": t.duration_secs}),
    );
  }
  let name = format!("library-{:016x}.json", fnv(&root.to_string_lossy()));
  std::fs::write(cache.join(name), serde_json::to_string(&legacy).unwrap()).unwrap();
}

#[test]
fn the_list_carries_the_genres_of_the_tags() {
  let (root, _, report) = fixture_lib(50, true);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  let listed = genres_by_rel(&core, &core.scan().unwrap());
  for fx in &report.tracks {
    let song = SongNames {
      title: &fx.title,
      artist: &fx.artist,
      album: &fx.album,
    };
    assert_eq!(listed[&fx.rel], listed_genres(&fx.genre, &song), "{}", fx.rel);
  }
  // A rebuild reads the same.
  core.rebuild_index().unwrap();
  assert_eq!(genres_by_rel(&core, &core.tracks().unwrap()), listed);
}

#[test]
fn a_tag_with_several_values_lists_every_one_in_every_format() {
  let (root, lib, report) = fixture_lib(10, false);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  for ext in ["m4a", "mp3", "flac", "opus", "ogg"] {
    let fx = report.tracks.iter().find(|t| t.rel.ends_with(ext)).unwrap();
    let abs = lib.abs(&rel(&fx.rel));
    set_genres(&abs, &["Jazz", "Music", "Hip-Hop/Rap", "jazz"]);
    // Another time than the list knows: the edit may have kept the size.
    let f = std::fs::OpenOptions::new().write(true).open(&abs).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(1800)).unwrap();
    let read = tags::read(&abs).unwrap();
    assert_eq!(read.genres, ["Jazz", "Music", "Hip-Hop/Rap", "jazz"], "{ext}");
    assert_eq!(read.genre, "Jazz", "{ext}: the field an edit changes is the first");
    let listed = genres_by_rel(&core, &core.scan().unwrap());
    assert_eq!(listed[&fx.rel], ["Jazz", "Hip-Hop"], "{ext}");
  }
}

#[test]
fn a_title_edit_keeps_the_genres() {
  let (root, lib, report) = fixture_lib(50, true);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  core.scan().unwrap();
  let fx = report
    .tracks
    .iter()
    .find(|t| t.genre == "Jazz; Ambient" && t.rel.ends_with("m4a"))
    .unwrap();
  let (edited, _) = core
    .write_tags(&lib.abs(&rel(&fx.rel)), "Another title", "Someone")
    .unwrap();
  assert_eq!(edited.genres, ["Jazz", "Ambient"]);
  core.undo_last().unwrap();
  assert_eq!(
    genres_by_rel(&core, &core.tracks().unwrap())[&fx.rel],
    ["Jazz", "Ambient"]
  );
}

#[test]
fn songs_seeded_without_a_read_have_no_genre_until_the_background_read() {
  let (root, _, _) = fixture_lib(50, true);
  let full = tempfile::tempdir().unwrap();
  let want = open(root.path(), full.path(), None).scan().unwrap();
  let app = tempfile::tempdir().unwrap();
  let cache = app.path().join("cache");
  write_legacy_cache(root.path(), &cache, &want);
  let core = open(root.path(), app.path(), Some(&cache));
  assert!(core.scan().unwrap().iter().all(|t| t.genres.is_empty()));
  let mut cursor = FillCursor::default();
  while core.fill_details(&mut cursor, 8).unwrap().left > 0 {}
  assert_eq!(core.tracks().unwrap(), want);
  assert!(want.iter().filter(|t| !t.genres.is_empty()).count() >= 30);
}
