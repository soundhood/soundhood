//! "Clean up song files" through the write path: the scan, the run over the library, its undo (also
//! after a restart, after a later change, half done), what is skipped and why, and what happens when
//! a file changes, a disk fills up or a check fails in the middle. Generated libraries only.

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::api::Core;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  clean_library, journal, last_clean, scan_extras, undo, BackPiece, CleanOptions, CleanReport, CleanScan, JournalEntry,
  Kind, Op,
};
use soundhood_core::manifest;
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags::{self, CleanKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use support::*;

/// The tracks of the fixture library that carry what a YouTube download leaves.
const DIRTY: usize = 7;

fn dirty_lib() -> (tempfile::TempDir, Library) {
  let (dir, lib, _) = fixture_lib(30, true);
  (dir, lib)
}

fn scan(lib: &Library) -> CleanScan {
  scan_extras(lib, &|_, _| {}, &|| false).unwrap()
}

fn everything() -> CleanOptions {
  CleanOptions {
    kinds: CleanKind::ALL.to_vec(),
    ..CleanOptions::default()
  }
}

fn run(lib: &Library, opts: &CleanOptions) -> CleanReport {
  clean_library(lib, opts, &|_, _| {}, &|| false).unwrap()
}

fn files(lib: &Library) -> manifest::Manifest {
  manifest::build(&lib.root).unwrap()
}

fn dirty_tracks(lib: &Library) -> Vec<RelPath> {
  let all = soundhood_core::fs::scan(&lib.root).unwrap();
  all
    .into_iter()
    .map(|f| f.rel)
    .filter(|r| !tags::extras(&lib.abs(r)).unwrap().extras.is_empty())
    .collect()
}

fn one_dirty(lib: &Library, ext: &str) -> RelPath {
  let d = dirty_tracks(lib);
  d.into_iter()
    .find(|r| r.file_name().ends_with(&format!(".{ext}")))
    .unwrap_or_else(|| panic!("no dirty {ext}"))
}

fn clean_entries(lib: &Library) -> Vec<JournalEntry> {
  entries(lib).into_iter().filter(|e| e.kind == Kind::Clean).collect()
}

#[test]
fn the_scan_counts_each_kind_and_writes_nothing() {
  let (_d, lib) = dirty_lib();
  let before = files(&lib);
  let steps = AtomicUsize::new(0);
  let s = scan_extras(
    &lib,
    &|_, total| {
      assert_eq!(total, 30);
      steps.fetch_add(1, Ordering::Relaxed);
    },
    &|| false,
  )
  .unwrap();
  assert_eq!(files(&lib), before);
  assert!(
    journal::read_all(&lib.root).unwrap().is_empty(),
    "a scan is not journaled"
  );
  assert_eq!(steps.load(Ordering::Relaxed), 31, "one step per file, and the start");
  assert_eq!(s.total, 30);
  assert!(!s.stopped && s.left.is_empty() && s.kept.is_empty(), "{s:?}");
  let of = |k: CleanKind| s.kinds.iter().find(|c| c.kind == k).map_or(0, |c| c.files);
  assert_eq!(of(CleanKind::Comment), DIRTY);
  assert_eq!(of(CleanKind::Description), DIRTY);
  // One download's genre is a list of keywords, shown whole.
  assert_eq!((of(CleanKind::VideoGenre), of(CleanKind::KeywordGenre)), (DIRTY - 1, 1));
  let keywords = s.kinds.iter().find(|c| c.kind == CleanKind::KeywordGenre).unwrap();
  assert_eq!(keywords.examples.len(), 1);
  assert!(keywords.examples[0].text.starts_with("Mira Velloux, "));
  assert!(keywords.examples[0].text.ends_with(", Orrin Tal"));
  // The untagged track keeps the encoder name of its template.
  assert!(of(CleanKind::Encoder) >= DIRTY);
  assert_eq!(of(CleanKind::ExtraPicture) + of(CleanKind::Purchase), 0);
  let comment = s.kinds.iter().find(|c| c.kind == CleanKind::Comment).unwrap();
  assert_eq!(comment.examples.len(), 3);
  assert!(comment.examples[0].text.starts_with("https://www.youtube.com/watch?v="));
  assert!(comment.bytes > 0);
  let in_all: usize = s.combinations.iter().map(|c| c.files).sum();
  assert_eq!(in_all, of(CleanKind::Encoder), "every file with extras is counted once");
}

/// What would go is shown whole, also when it is in several fields, and for every file.
#[test]
fn every_keyword_list_is_shown_whole_before_it_goes() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let a = audio(&lib, &fixture);
  let texts = ["Some Band", "dj set", "Jazz", "summer mix", "Some Place"];
  let whole = texts.join("; ");
  let mut songs: Vec<RelPath> = Vec::new();
  for ext in ["flac", "opus", "ogg", "m4a"] {
    let r = rel(&format!("many.{ext}"));
    std::fs::copy(lib.abs(&track_with_ext(&fixture, ext)), lib.abs(&r)).unwrap();
    set_genres(&lib, &r, &texts);
    songs.push(r);
  }
  for (name, frames) in [
    ("nul", vec![text(b"TCON", &texts.join("\0"))]),
    ("frames", texts.map(|t| text(b"TCON", t)).to_vec()),
  ] {
    songs.push(put(&lib, &format!("{name}.mp3"), &mp3(4, &frames, &a, b"")));
  }
  let list = |i: usize| format!("Band {i}, dj set {i}, summer mix {i}, Some Place {i}");
  for i in 0..30 {
    let r = put(
      &lib,
      &format!("list {i}.mp3"),
      &mp3(4, &[text(b"TCON", &list(i))], &a, b""),
    );
    songs.push(r);
  }
  let keywords = |s: &CleanScan| s.kinds.iter().find(|k| k.kind == CleanKind::KeywordGenre).cloned();
  let found = keywords(&scan(&lib)).unwrap();
  assert_eq!((found.files, found.examples.len()), (songs.len(), songs.len()));
  let shown = |r: &RelPath| &found.examples.iter().find(|e| e.path == r.as_str()).unwrap().text;
  for r in &songs[..6] {
    let text = shown(r).replace(" / ", "; ");
    assert!(texts.iter().all(|t| text.contains(t)), "{r}: {text}");
    if !r.as_str().ends_with("mp3") {
      assert_eq!(text, whole, "{r}");
    }
  }
  for i in 0..30 {
    assert_eq!(*shown(&rel(&format!("list {i}.mp3"))), list(i));
  }
  let before: Vec<Vec<u8>> = songs.iter().map(|r| read_bytes(&lib, r)).collect();
  let opts = CleanOptions {
    kinds: vec![CleanKind::KeywordGenre],
    ..CleanOptions::default()
  };
  let report = run(&lib, &opts);
  assert_eq!(report.cleaned.len(), songs.len(), "{:?}", report.report);
  assert!(keywords(&scan(&lib)).is_none());
  assert!(songs.iter().all(|r| tags::read(&lib.abs(r)).unwrap().genres.is_empty()));
  undo::undo_batch(&lib, &report.report.batch).unwrap();
  for (r, bytes) in songs.iter().zip(before) {
    assert!(read_bytes(&lib, r) == bytes, "{r}");
  }
}

#[test]
fn a_stopped_scan_says_so() {
  let (_d, lib) = dirty_lib();
  let s = scan_extras(&lib, &|_, _| {}, &|| true).unwrap();
  assert!(s.stopped);
  assert_eq!((s.total, s.kinds.len()), (0, 0));
}

#[test]
fn a_run_cleans_the_library_as_one_change_and_one_undo_takes_it_all_back() {
  let (_d, lib) = dirty_lib();
  let before = files(&lib);
  let others: Vec<(RelPath, Vec<u8>)> = {
    let dirty = dirty_tracks(&lib);
    soundhood_core::fs::scan(&lib.root)
      .unwrap()
      .into_iter()
      .filter(|f| !dirty.contains(&f.rel))
      .map(|f| (f.rel.clone(), read_bytes(&lib, &f.rel)))
      .collect()
  };
  let dirty = dirty_tracks(&lib);
  let tags_before: Vec<tags::TagRead> = dirty.iter().map(|r| tags::read(&lib.abs(r)).unwrap()).collect();
  let sizes: Vec<u64> = dirty
    .iter()
    .map(|r| std::fs::metadata(lib.abs(r)).unwrap().len())
    .collect();

  let r = run(&lib, &everything());
  assert_eq!(r.report.applied.len(), dirty.len(), "{}", show(&r.report));
  assert!(r.report.skipped.is_empty() && r.report.failed.is_empty() && !r.report.aborted && !r.stopped);
  assert_eq!((r.total, r.nothing), (30, 30 - dirty.len()));
  assert_eq!(r.cleaned.len(), dirty.len());
  assert!(r.bytes > 0);
  for (rel, was) in &others {
    assert_eq!(&read_bytes(&lib, rel), was, "{rel} was not to be touched");
  }
  for ((rel, was), size) in dirty.iter().zip(&tags_before).zip(sizes) {
    let now = tags::read(&lib.abs(rel)).unwrap();
    let mut want = was.clone();
    want.comment = String::new();
    if was.genre == "Music" || was.genre.starts_with("Mira Velloux, ") {
      want.genre = String::new();
      want.genres.clear();
    }
    assert_eq!(now, want, "{rel}");
    assert_eq!(
      std::fs::metadata(lib.abs(rel)).unwrap().len(),
      size,
      "{rel} keeps its size"
    );
  }
  assert!(dirty_tracks(&lib).is_empty());
  assert!(temps(&lib.root).is_empty());
  let all = clean_entries(&lib);
  assert!(all.iter().all(|e| e.committed && e.batch == r.report.batch));

  // Again: nothing to do, nothing journaled.
  let again = run(&lib, &everything());
  assert_eq!((again.report.applied.len(), again.nothing), (0, 30));
  assert_eq!(clean_entries(&lib).len(), all.len());

  // One undo for the whole run, through the one "last change" too.
  let last = undo::last_change(&lib).unwrap().unwrap();
  assert_eq!(
    (last.batch.as_str(), last.count),
    (r.report.batch.as_str(), dirty.len())
  );
  assert_eq!(last_clean(&lib).unwrap().unwrap().batch, r.report.batch);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), dirty.len(), "{}", show(&u));
  assert_eq!(files(&lib), before, "every file is byte for byte as it was");
  assert!(temps(&lib.root).is_empty());
  assert!(undo::last_change(&lib).unwrap().is_none() && last_clean(&lib).unwrap().is_none());
  assert!(undo::undo_batch(&lib, &r.report.batch).is_err(), "undone already");
}

#[test]
fn two_kinds_in_sequence_undo_one_by_one() {
  let (_d, lib) = dirty_lib();
  let before = files(&lib);
  let only = |k: CleanKind| CleanOptions {
    kinds: vec![k],
    ..CleanOptions::default()
  };
  let first = run(&lib, &only(CleanKind::Comment));
  let between = files(&lib);
  let second = run(&lib, &only(CleanKind::Description));
  assert_eq!((first.cleaned.len(), second.cleaned.len()), (DIRTY, DIRTY));
  assert_eq!(second.cleaned[0].kinds, [CleanKind::Description]);
  // The first one is under the second now: refused file by file, nothing forced.
  let after = files(&lib);
  let u = undo::undo_batch(&lib, &first.report.batch).unwrap();
  assert!(u.applied.is_empty());
  assert_eq!(u.skipped.len(), DIRTY);
  assert!(u.skipped.iter().all(|s| s.reason == "changed since, not undone"));
  assert_eq!(files(&lib), after);
  // In the right order both go back exactly; the refused undo does not block the later one. The undo
  // gives the files a new time (past the 2 s that are allowed for clocks): the first run is still offered.
  std::thread::sleep(std::time::Duration::from_millis(2300));
  assert_eq!(last_clean(&lib).unwrap().unwrap().batch, second.report.batch);
  undo::undo_batch(&lib, &second.report.batch).unwrap();
  assert_eq!(files(&lib), between);
  let last = last_clean(&lib).unwrap().expect("the first run can still be undone");
  assert_eq!((last.batch.as_str(), last.count), (first.report.batch.as_str(), DIRTY));
  // A change made some other way after that undo ends it for that file.
  let other = rel(&first.cleaned[0].path);
  let (bytes, later) = (
    read_bytes(&lib, &other),
    std::time::SystemTime::now() + std::time::Duration::from_secs(60),
  );
  let f = std::fs::OpenOptions::new().write(true).open(lib.abs(&other)).unwrap();
  f.set_modified(later).unwrap();
  drop(f);
  assert_eq!(last_clean(&lib).unwrap().unwrap().count, DIRTY - 1);
  std::fs::write(lib.abs(&other), bytes).unwrap();
  let u = undo::undo_batch(&lib, &first.report.batch).unwrap();
  assert_eq!(u.applied.len(), DIRTY, "{}", show(&u));
  assert_eq!(files(&lib), before);
}

#[test]
fn undo_works_after_a_restart_and_for_a_run_behind_other_changes() {
  let (d, lib) = dirty_lib();
  let before = files(&lib);
  let data = tempfile::tempdir().unwrap();
  let (core, _) = Core::open(d.path(), data.path(), None).unwrap();
  core.scan().unwrap();
  let r = core.clean_run(&everything(), &|_, _| {}, &|| false).unwrap();
  assert!(r.report.applied.len() >= DIRTY);
  let comment = |core: &Core| core.clean_scan(&|_, _| {}, &|| false).unwrap().kinds.len();
  assert_eq!(comment(&core), 0);
  core.playlist_create("Made Afterwards").unwrap();
  drop(core);

  let (core, _) = Core::open(d.path(), data.path(), None).unwrap();
  core.scan().unwrap();
  let last = core.last_clean().unwrap().expect("still there after a restart");
  assert_eq!(last.batch, r.report.batch);
  assert_ne!(core.last_change().unwrap().unwrap().batch, last.batch);
  let u = core.undo_batch(&last.batch).unwrap();
  assert_eq!(u.applied.len(), r.report.applied.len(), "{}", show(&u));
  core.playlist_delete("Made Afterwards").ok();
  let now = files(&lib);
  let audio = |m: &manifest::Manifest| -> Vec<(String, String)> {
    m.files
      .iter()
      .filter(|f| !f.rel.as_str().starts_with("_Playlists"))
      .map(|f| (f.rel.to_string(), f.blake3.clone()))
      .collect()
  };
  assert_eq!(audio(&now), audio(&before));
}

#[test]
fn a_later_tag_edit_blocks_the_undo_of_that_file_only() {
  let (_d, lib) = dirty_lib();
  let edited = one_dirty(&lib, "m4a");
  let others = dirty_tracks(&lib).len() - 1;
  let r = run(&lib, &everything());
  let edit = apply(
    &lib,
    vec![Op::WriteTags {
      rel: edited.clone(),
      changes: TagSet {
        title: Some("Edited Later".into()),
        ..TagSet::default()
      },
    }],
    &ApplyOptions::default(),
  );
  assert_eq!(edit.applied.len(), 1, "{}", show(&edit));
  let kept = read_bytes(&lib, &edited);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), others);
  assert_eq!(u.skipped.len(), 1);
  assert_eq!(u.skipped[0].reason, "changed since, not undone");
  assert_eq!(read_bytes(&lib, &edited), kept, "nothing is forced");
  // The edit itself still undoes.
  let u = undo::undo_batch(&lib, &edit.batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert_eq!(tags::read(&lib.abs(&edited)).unwrap().comment, "");
}

#[test]
fn an_undo_cut_short_can_be_run_again_and_only_does_the_rest() {
  let (_d, lib) = dirty_lib();
  let before = files(&lib);
  let r = run(&lib, &everything());
  let held = one_dirty_after(&lib, &r);
  // One file cannot be put back now.
  let abs = lib.abs(&held);
  set_readonly(&abs, true);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  set_readonly(&abs, false);
  assert_eq!(u.skipped.len(), 1, "{}", show(&u));
  assert_eq!(u.skipped[0].reason, "read-only file");
  let left = last_clean(&lib).unwrap().expect("one file left to put back");
  assert_eq!((left.batch.as_str(), left.count), (r.report.batch.as_str(), 1));
  let again = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(again.applied.len(), 1, "{}", show(&again));
  assert!(again.skipped.is_empty(), "files put back already are not tried again");
  assert_eq!(files(&lib), before);
  assert!(undo::undo_batch(&lib, &r.report.batch).is_err());
}

fn one_dirty_after(lib: &Library, r: &CleanReport) -> RelPath {
  let _ = lib;
  rel(&r.cleaned[2].path)
}

fn set_readonly(abs: &Path, on: bool) {
  let mut p = std::fs::metadata(abs).unwrap().permissions();
  #[allow(clippy::permissions_set_readonly_false)]
  p.set_readonly(on);
  std::fs::set_permissions(abs, p).unwrap();
}

#[test]
fn read_only_playing_fresh_and_unreadable_files_are_left_with_their_reason() {
  let (_d, lib) = dirty_lib();
  let dirty = dirty_tracks(&lib);
  let (ro, playing, fresh) = (&dirty[0], &dirty[1], &dirty[2]);
  set_readonly(&lib.abs(ro), true);
  let bytes = read_bytes(&lib, fresh);
  std::fs::write(lib.abs(fresh), bytes).unwrap(); // just written by someone else
  std::fs::write(lib.root.join("broken.m4a"), b"\0\0\0\x18ftypM4A nothing else").unwrap();
  let opts = CleanOptions {
    protected: vec![playing.clone()],
    ..everything()
  };
  let r = run(&lib, &opts);
  set_readonly(&lib.abs(ro), false);
  let reason = |p: &str| r.report.skipped.iter().find(|s| s.path == p).map(|s| s.reason.clone());
  assert_eq!(reason(ro.as_str()).as_deref(), Some("read-only file"));
  assert_eq!(reason(playing.as_str()).as_deref(), Some("playing now"));
  assert!(reason(fresh.as_str()).unwrap().starts_with("changed a few seconds ago"));
  assert!(reason("broken.m4a").unwrap().contains("could not be read"));
  assert_eq!(r.report.applied.len(), dirty.len() - 3, "{}", show(&r.report));
  assert!(r.report.failed.is_empty());
  let s = scan(&lib);
  assert_eq!(s.left.len(), 1, "{:?}", s.left);
  assert_eq!((s.left[0].files, s.left[0].path.as_str()), (1, "broken.m4a"));

  // The playing song is done last, on its own, in the same batch: one undo takes it back too.
  age(&lib.abs(fresh));
  let last = CleanOptions {
    only: Some(vec![playing.clone()]),
    batch: Some(r.report.batch.clone()),
    ..everything()
  };
  let p = run(&lib, &last);
  assert_eq!(p.report.batch, r.report.batch);
  assert_eq!(p.report.applied.len(), 1, "{}", show(&p.report));
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), dirty.len() - 2, "{}", show(&u));
  // A batch that is no clean-up of this device, or was undone, is never continued.
  let other = run(&lib, &last);
  assert_ne!(other.report.batch, r.report.batch);
}

#[cfg(windows)]
#[test]
fn a_file_another_program_holds_is_skipped() {
  use std::os::windows::fs::OpenOptionsExt;
  let (_d, lib) = dirty_lib();
  let held = one_dirty(&lib, "m4a");
  let holder = std::fs::OpenOptions::new()
    .read(true)
    .share_mode(1)
    .open(lib.abs(&held))
    .unwrap();
  let r = run(&lib, &everything());
  drop(holder);
  assert_eq!(r.report.skipped.len(), 1, "{}", show(&r.report));
  assert_eq!(r.report.skipped[0].reason, "file in use");
  assert!(temps(&lib.root).is_empty());
  // Running it again does exactly that file.
  let again = run(&lib, &everything());
  assert_eq!(again.report.applied.len(), 1);
}

/// An ID3v2.3 tag with a title and a comment.
fn id3_tag(comment: &str) -> Vec<u8> {
  let frame = |id: &[u8], body: &[u8]| {
    let mut f = id.to_vec();
    f.extend((body.len() as u32).to_be_bytes());
    f.extend([0, 0]);
    f.extend(body);
    f
  };
  let body = [
    frame(b"TIT2", b"\0Two Tags"),
    frame(b"COMM", format!("\0eng\0{comment}").as_bytes()),
    vec![0; 64],
  ]
  .concat();
  let n = body.len();
  let mut t = b"ID3\x03\0\0\0\0".to_vec();
  t.extend([(n >> 7) as u8 & 0x7f, n as u8 & 0x7f]);
  t.extend(body);
  t
}

/// An MP3 with two ID3v2 tags in a row, each with a comment: the second comment is what a player reads
/// once the first is gone, so no clean-up of it can check out.
fn two_tags(lib: &Library, name: &str) {
  let tone = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/audio/tone.mp3")).unwrap();
  let end = 10 + tone[6..10].iter().fold(0, |n, b| (n << 7) | usize::from(*b));
  let at = lib.root.join(name);
  std::fs::write(&at, [&id3_tag("one"), &id3_tag("two"), &tone[end..]].concat()).unwrap();
  age(&at);
}

#[test]
fn songs_that_can_never_be_cleaned_do_not_stop_a_run() {
  let (_d, lib) = dirty_lib();
  // Three neighbours before every other file, one among the others, one after them.
  for name in ["0a.mp3", "0b.mp3", "0c.mp3", "Glass 2.mp3", "zz.mp3"] {
    two_tags(&lib, name);
  }
  let before: Vec<Vec<u8>> = ["0a.mp3", "zz.mp3"].map(|n| read_bytes(&lib, &rel(n))).to_vec();
  let dirty = dirty_tracks(&lib).len();
  let r = run(&lib, &everything());
  assert!(!r.report.aborted, "{}", show(&r.report));
  assert_eq!(r.report.applied.len(), dirty - 5, "{}", show(&r.report));
  assert!(r.report.failed.is_empty());
  assert_eq!(r.report.skipped.len(), 5);
  for s in &r.report.skipped {
    assert_eq!(
      s.reason,
      "its other tags would read differently afterwards, so nothing was changed"
    );
  }
  let after: Vec<Vec<u8>> = ["0a.mp3", "zz.mp3"].map(|n| read_bytes(&lib, &rel(n))).to_vec();
  assert_eq!(after, before);
  assert!(temps(&lib.root).is_empty());
  let e = clean_entries(&lib);
  let e = e.iter().find(|e| e.path_after == Some(rel("0a.mp3"))).unwrap();
  let note = e.note.as_deref().unwrap();
  assert!(note.starts_with("not applied: the tags read back differ"), "{note}");
  // A later run meets them first, and still does what is new.
  let new = rel("zzz new.m4a");
  let (_f, fresh) = dirty_lib();
  std::fs::write(lib.abs(&new), read_bytes(&fresh, &one_dirty(&fresh, "m4a"))).unwrap();
  age(&lib.abs(&new));
  let again = run(&lib, &everything());
  assert_eq!(again.cleaned.len(), 1, "{}", show(&again.report));
  assert_eq!(again.cleaned[0].path, new.as_str());
}

/// A cloud file whose bytes are not on this device is neither opened nor changed, and said so.
#[cfg(windows)]
#[test]
fn files_that_are_online_only_are_left_alone() {
  use std::os::windows::fs::MetadataExt;
  const OFFLINE: u32 = 0x1000;
  let (_d, lib) = dirty_lib();
  let away = one_dirty(&lib, "m4a");
  let dirty = dirty_tracks(&lib).len();
  let before = read_bytes(&lib, &away);
  set_attributes(&lib.abs(&away), OFFLINE);
  let attrs = || std::fs::metadata(lib.abs(&away)).unwrap().file_attributes();
  if attrs() & OFFLINE == 0 {
    return; // this disk does not keep the mark
  }
  let s = scan(&lib);
  assert_eq!(s.left.len(), 1, "{:?}", s.left);
  assert_eq!(s.left[0].name, "online only, not on this device");
  assert_eq!((s.left[0].files, s.left[0].path.as_str()), (1, away.as_str()));
  let r = run(&lib, &everything());
  assert_eq!(r.report.applied.len(), dirty - 1, "{}", show(&r.report));
  assert_eq!(r.report.skipped.len(), 1);
  assert_eq!(r.report.skipped[0].reason, "online only, not on this device");
  assert_eq!(attrs() & OFFLINE, OFFLINE);
  set_attributes(&lib.abs(&away), 0x80);
  assert_eq!(read_bytes(&lib, &away), before);
}

#[cfg(windows)]
fn set_attributes(abs: &Path, attributes: u32) {
  use std::os::windows::ffi::OsStrExt;
  #[link(name = "kernel32")]
  extern "system" {
    fn SetFileAttributesW(file_name: *const u16, attributes: u32) -> i32;
  }
  let wide: Vec<u16> = abs.as_os_str().encode_wide().chain(Some(0)).collect();
  // SAFETY: a NUL-terminated UTF-16 string that outlives the call, which only reads it.
  assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), attributes) }, 0);
}

/// A clean-up made under another device id (the app was installed again, or the other device made it) is
/// offered while its files are here as it left them, and only when this device has none of its own.
#[test]
fn a_clean_up_of_another_device_id_is_offered_while_its_files_are_here() {
  let (_d, old) = dirty_lib();
  let before = files(&old);
  let r = run(&old, &everything());
  let mut lib = old.clone();
  lib.device = soundhood_core::model::DeviceId("a-new-id".into());
  let last = last_clean(&lib).unwrap().expect("made under the old id");
  assert_eq!(
    (last.batch.as_str(), last.other_device),
    (r.report.batch.as_str(), true)
  );
  assert_eq!(last.count, r.cleaned.len());
  assert!(serde_json::to_string(&last).unwrap().contains("\"other_device\":true"));
  let mine = last_clean(&old).unwrap().unwrap();
  assert!(!mine.other_device && !serde_json::to_string(&mine).unwrap().contains("other_device"));

  // The other device's record came with the sync, its files did not: there is nothing to put back here.
  let (_e, other) = dirty_lib();
  let copy = other.root.join("_Soundhood/journal").join(DEVICE);
  std::fs::create_dir_all(&copy).unwrap();
  let journal = old.root.join("_Soundhood/journal").join(DEVICE);
  for f in std::fs::read_dir(journal).unwrap() {
    let f = f.unwrap();
    std::fs::copy(f.path(), copy.join(f.file_name())).unwrap();
  }
  let there = Library {
    device: lib.device.clone(),
    ..other.clone()
  };
  assert!(last_clean(&there).unwrap().is_none());

  // Undone there, where it can be; that says nothing about the files of the device that made it.
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), r.cleaned.len(), "{}", show(&u));
  assert_eq!(files(&lib), before);
  assert!(last_clean(&lib).unwrap().is_none());
  assert!(undo::undo_batch(&lib, &r.report.batch).is_err(), "undone already");
}

/// Two copies of a library whose journals travel and whose cleaned files do not (the phone's sync compares
/// sizes): an undo on one is no undo on the other.
#[test]
fn an_undo_on_one_device_does_not_block_the_other_ones() {
  let (_d, pc) = dirty_lib();
  let before = files(&pc);
  let r = run(&pc, &everything());
  let phone_dir = tempfile::tempdir().unwrap();
  copy_dir(&pc.root, phone_dir.path());
  let phone = Library {
    root: phone_dir.path().to_path_buf(),
    device: soundhood_core::model::DeviceId("phone".into()),
    platform: pc.platform,
  };
  let u = undo::undo_batch(&phone, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), r.cleaned.len(), "{}", show(&u));
  // The phone's journal reaches the PC.
  copy_dir(
    &phone.root.join("_Soundhood/journal/phone"),
    &pc.root.join("_Soundhood/journal/phone"),
  );
  assert_eq!(last_clean(&pc).unwrap().unwrap().count, r.cleaned.len());
  let u = undo::undo_batch(&pc, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), r.cleaned.len(), "{}", show(&u));
  assert_eq!(files(&pc), before);
}

/// Copies a folder with its file times.
fn copy_dir(from: &Path, to: &Path) {
  std::fs::create_dir_all(to).unwrap();
  for e in std::fs::read_dir(from).unwrap() {
    let e = e.unwrap();
    let dest = to.join(e.file_name());
    if e.path().is_dir() {
      copy_dir(&e.path(), &dest);
    } else {
      std::fs::copy(e.path(), &dest).unwrap();
      let f = std::fs::OpenOptions::new().write(true).open(&dest).unwrap();
      f.set_modified(std::fs::metadata(e.path()).unwrap().modified().unwrap())
        .unwrap();
    }
  }
}

#[test]
fn the_undo_of_a_clean_up_says_how_far_it_is() {
  let (_d, lib) = dirty_lib();
  let r = run(&lib, &everything());
  let n = r.cleaned.len();
  let seen = std::sync::Mutex::new(Vec::new());
  undo::undo_batch_with(&lib, &r.report.batch, &|done, total| {
    seen.lock().unwrap().push((done, total))
  })
  .unwrap();
  assert_eq!(*seen.lock().unwrap(), (0..=n).map(|i| (i, n)).collect::<Vec<_>>());
  // Any other undo is one file or a few: nothing to count.
  let edit = apply(
    &lib,
    vec![Op::WriteTags {
      rel: one_dirty(&lib, "m4a"),
      changes: TagSet {
        title: Some("Edited".into()),
        ..TagSet::default()
      },
    }],
    &ApplyOptions::default(),
  );
  undo::undo_batch_with(&lib, &edit.batch, &|_, _| panic!("not a clean-up")).unwrap();
}

/// The journal is read at every start and after every edit: what was removed stands in it once, and only
/// when it is short.
#[test]
fn the_journal_stays_small_whatever_was_removed() {
  let (_d, lib) = dirty_lib();
  let target = one_dirty(&lib, "flac");
  add_flac_picture(&lib.abs(&target), 2000);
  age(&lib.abs(&target));
  let r = run(&lib, &everything());
  let dir = lib.root.join("_Soundhood/journal").join(DEVICE);
  let mut with_removed = 0;
  for f in std::fs::read_dir(dir).unwrap() {
    for line in std::fs::read_to_string(f.unwrap().path()).unwrap().lines() {
      assert!(line.len() < 6000, "a line of {} bytes", line.len());
      if line.contains("\"removed\"") {
        with_removed += 1;
        assert!(line.contains("ready: the checked copy"), "{line}");
      }
    }
  }
  assert_eq!(with_removed, r.cleaned.len(), "once per song");
  let all = clean_entries(&lib);
  let big = all.iter().find(|e| e.path_after.as_ref() == Some(&target)).unwrap();
  let removed = big.removed.as_ref().expect("the fold keeps it from the ready line");
  assert!(
    removed.stored.is_some(),
    "more than about 1 KB goes to a file of its own"
  );
  let last = undo::last_change(&lib).unwrap().unwrap();
  assert_eq!(
    (last.batch.as_str(), last.count),
    (r.report.batch.as_str(), r.cleaned.len())
  );
}

#[test]
fn stopping_leaves_whole_files_and_running_again_goes_on() {
  let (_d, lib) = dirty_lib();
  let before = files(&lib);
  let dirty = dirty_tracks(&lib).len();
  let done = AtomicUsize::new(0);
  // Asked before each file: stop once three files were cleaned.
  let r = clean_library(&lib, &everything(), &|_, _| {}, &|| {
    let n = clean_entries(&lib).iter().filter(|e| e.committed).count();
    done.store(n, Ordering::Relaxed);
    n >= 3
  })
  .unwrap();
  assert!(r.stopped);
  assert_eq!(r.report.applied.len(), 3);
  assert!(temps(&lib.root).is_empty());
  let rest = run(&lib, &everything());
  assert_eq!(rest.report.applied.len(), dirty - 3, "{}", show(&rest.report));
  assert!(dirty_tracks(&lib).is_empty());
  // Two runs, two changes; the newest is offered first, then the other.
  for _ in 0..2 {
    let last = last_clean(&lib).unwrap().unwrap();
    undo::undo_batch(&lib, &last.batch).unwrap();
  }
  assert_eq!(files(&lib), before);
}

#[test]
fn the_journal_keeps_what_went_and_large_pictures_in_a_file_of_their_own() {
  let (_d, lib) = dirty_lib();
  let target = one_dirty(&lib, "flac");
  add_flac_picture(&lib.abs(&target), 90_000);
  age(&lib.abs(&target));
  let before = files(&lib);
  let r = run(&lib, &everything());
  let e = clean_entries(&lib);
  let of = |r: &RelPath| e.iter().find(|e| e.path_after.as_ref() == Some(r)).unwrap();
  let big = of(&target).removed.as_ref().unwrap();
  assert!(big.items.iter().any(|x| x.kind == CleanKind::ExtraPicture));
  let name = big.stored.as_deref().expect("more than a line carries");
  let stored = lib.root.join("_Soundhood/removed").join(DEVICE).join(name);
  assert!(std::fs::metadata(&stored).unwrap().len() > 90_000);
  assert!(big.back.iter().any(|p| matches!(p, BackPiece::Stored(..))));
  let small = of(&one_of(&r, "m4a")).removed.as_ref().unwrap().clone();
  assert!(small.stored.is_none());
  assert!(small
    .items
    .iter()
    .any(|x| x.kind == CleanKind::Comment && x.text.contains("youtube")));

  // Without its stored bytes the file is refused, and the rest still goes back.
  let kept = std::fs::read(&stored).unwrap();
  std::fs::remove_file(&stored).unwrap();
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.skipped.len(), 1, "{}", show(&u));
  assert_eq!(
    u.skipped[0].reason,
    "not undone: what was removed is no longer on record"
  );
  // Damaged: what it would build is not the original, so nothing is put in place.
  let cleaned = read_bytes(&lib, &target);
  let mut bad = kept.clone();
  bad[5000] ^= 1;
  std::fs::write(&stored, &bad).unwrap();
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.failed.len(), 1, "{}", show(&u));
  assert_eq!(read_bytes(&lib, &target), cleaned);
  assert!(temps(&lib.root).is_empty());
  // There again (it came with the sync): the file goes back.
  std::fs::write(&stored, &kept).unwrap();
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert_eq!(files(&lib), before);
}

fn one_of(r: &CleanReport, ext: &str) -> RelPath {
  rel(
    &r.cleaned
      .iter()
      .find(|c| c.path.ends_with(&format!(".{ext}")))
      .unwrap()
      .path,
  )
}

/// Adds a back cover of `len` bytes to a FLAC, right after its STREAMINFO.
fn add_flac_picture(abs: &Path, len: usize) {
  let old = std::fs::read(abs).unwrap();
  let mut p = 4u32.to_be_bytes().to_vec(); // back cover
  p.extend_from_slice(&10u32.to_be_bytes());
  p.extend_from_slice(b"image/jpeg");
  p.extend_from_slice(&0u32.to_be_bytes());
  p.extend_from_slice(&[0; 16]);
  p.extend_from_slice(&(len as u32).to_be_bytes());
  p.extend((0..len).map(|i| (i % 251) as u8));
  let mut block = vec![6];
  block.extend_from_slice(&(p.len() as u32).to_be_bytes()[1..]);
  block.extend(p);
  let at = 4 + 4 + 34;
  let out = [&old[..at], &block, &old[at..]].concat();
  std::fs::write(abs, out).unwrap();
}

/// Two files whose names differ only in Unicode form are two files: both are cleaned, and both go
/// back, also when the undo is run in two parts.
#[test]
fn names_that_differ_only_in_unicode_form_are_two_files() {
  let (_d, lib) = dirty_lib();
  let from = one_dirty(&lib, "m4a");
  let (nfc, nfd) = (rel("Caf\u{e9} Lumi\u{e8}re.m4a"), rel("Cafe\u{301} Lumie\u{300}re.m4a"));
  std::fs::copy(lib.abs(&from), lib.abs(&nfc)).unwrap();
  if lib.abs(&nfd).exists() {
    return; // this disk folds the two names into one
  }
  std::fs::copy(lib.abs(&from), lib.abs(&nfd)).unwrap();
  age(&lib.abs(&nfc));
  age(&lib.abs(&nfd));
  let before = files(&lib);
  let opts = CleanOptions {
    only: Some(vec![nfc.clone(), nfd.clone()]),
    ..everything()
  };
  let r = run(&lib, &opts);
  assert_eq!(r.report.applied.len(), 2, "{}", show(&r.report));
  set_readonly(&lib.abs(&nfd), true);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  set_readonly(&lib.abs(&nfd), false);
  assert_eq!((u.applied.len(), u.skipped.len()), (1, 1), "{}", show(&u));
  assert_eq!(last_clean(&lib).unwrap().unwrap().count, 1);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert_eq!(files(&lib), before);
}

/// The wire shapes the UI reads (app/src/features/clean).
#[test]
fn the_scan_and_the_report_have_the_shape_the_ui_reads() {
  let (_d, lib) = dirty_lib();
  let json = serde_json::to_value(scan(&lib)).unwrap();
  for key in ["total", "kinds", "combinations", "left", "kept", "stopped"] {
    assert!(json.get(key).is_some(), "{key} in {json}");
  }
  assert_eq!(json["kinds"][0]["kind"], "comment");
  assert!(json["kinds"][0]["examples"][0]["text"]
    .as_str()
    .unwrap()
    .contains("youtube"));
  let json = serde_json::to_value(run(&lib, &everything())).unwrap();
  for key in [
    "batch", "applied", "skipped", "failed", "aborted", "cleaned", "nothing", "total", "bytes", "stopped",
  ] {
    assert!(json.get(key).is_some(), "{key} in {json}");
  }
  assert_eq!(json["cleaned"][0]["kinds"][0], "comment");
  let kinds: Vec<serde_json::Value> = CleanKind::ALL
    .iter()
    .map(|k| serde_json::to_value(k).unwrap())
    .collect();
  let names: Vec<&str> = kinds.iter().filter_map(|k| k.as_str()).collect();
  assert_eq!(
    names,
    [
      "comment",
      "description",
      "link",
      "encoder",
      "purchase",
      "video_genre",
      "keyword_genre",
      "extra_picture",
      "text",
      "other"
    ]
  );
}

#[test]
fn names_playlists_and_everything_else_stay() {
  let (_d, lib) = dirty_lib();
  let names = |m: &manifest::Manifest| m.files.iter().map(|f| f.rel.to_string()).collect::<Vec<_>>();
  let lists = |lib: &Library| -> Vec<(PathBuf, Vec<u8>)> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(lib.root.join("_Playlists"))
      .unwrap()
      .map(|e| e.unwrap().path())
      .collect();
    v.sort();
    v.into_iter().map(|p| (p.clone(), std::fs::read(p).unwrap())).collect()
  };
  let (n, l) = (names(&files(&lib)), lists(&lib));
  run(&lib, &everything());
  assert_eq!(names(&files(&lib)), n);
  assert_eq!(lists(&lib), l);
}

#[cfg(feature = "fault-injection")]
mod faults {
  use super::*;
  use soundhood_core::ingest::fault;
  use soundhood_core::ingest::tagwrite::cleanup_orphans;

  /// A sync client puts a newer version there right before the rename: it stays.
  #[test]
  fn a_file_changed_in_the_middle_is_left_as_it_is_now() {
    let (_d, lib) = dirty_lib();
    let target = one_dirty(&lib, "m4a");
    let abs = lib.abs(&target);
    let newer = {
      let mut b = read_bytes(&lib, &target);
      let n = b.len();
      b[n - 1] ^= 1;
      b
    };
    let (a, n) = (abs.clone(), newer.clone());
    fault::once_at("before_replace", &abs, move || std::fs::write(a, n).unwrap());
    let r = run(&lib, &everything());
    assert_eq!(r.report.skipped.len(), 1, "{}", show(&r.report));
    assert_eq!(r.report.skipped[0].reason, "changed since, not changed");
    assert_eq!(read_bytes(&lib, &target), newer);
    assert!(temps(&lib.root).is_empty());
    let e = clean_entries(&lib);
    let e = e.iter().find(|e| e.path_after.as_ref() == Some(&target)).unwrap();
    assert!(!e.committed && e.note.as_deref().unwrap().starts_with("not applied"));
    cleanup_orphans(&lib).unwrap();
    assert_eq!(read_bytes(&lib, &target), newer);
  }

  /// The copy is damaged on its way to disk (a full disk, a bad drive): the original stays.
  #[test]
  fn a_damaged_copy_never_replaces_the_file() {
    let (_d, lib) = dirty_lib();
    let before = files(&lib);
    let dirty = dirty_tracks(&lib);
    for t in &dirty[..3] {
      let abs = lib.abs(t);
      let dir = abs.parent().unwrap().to_path_buf();
      fault::once_at("after_tmp", &abs, move || {
        for f in std::fs::read_dir(&dir).unwrap() {
          let p = f.unwrap().path();
          if p.file_name().unwrap().to_string_lossy().starts_with(".soundhood-tmp-") {
            let mut b = std::fs::read(&p).unwrap();
            let n = b.len() - 50;
            b.truncate(n);
            std::fs::write(&p, b).unwrap();
          }
        }
      });
    }
    let r = run(&lib, &everything());
    assert_eq!(r.report.failed.len(), 3, "{}", show(&r.report));
    assert!(r
      .report
      .failed
      .iter()
      .all(|f| f.error == "not changed: the rewritten copy did not check out"));
    assert!(r.report.aborted, "three in a row stop the run");
    assert!(r.report.applied.is_empty());
    assert_eq!(files(&lib), before);
    assert!(temps(&lib.root).is_empty());
    assert!(last_clean(&lib).unwrap().is_none());
    // The next run is free to do them.
    let again = run(&lib, &everything());
    assert_eq!(again.report.applied.len(), dirty.len());
  }
}

/// Every generated file, in every format, with and without each kind: whatever is cleaned goes back.
#[test]
fn each_kind_alone_goes_back_exactly() {
  for kind in CleanKind::ALL {
    let (_d, lib, _) = fixture_lib(30, true);
    let target = one_dirty(&lib, "flac");
    add_flac_picture(&lib.abs(&target), 300);
    age(&lib.abs(&target));
    let before = files(&lib);
    let opts = CleanOptions {
      kinds: vec![kind],
      ..CleanOptions::default()
    };
    let r = run(&lib, &opts);
    assert!(
      r.report.skipped.is_empty() && r.report.failed.is_empty(),
      "{kind:?}: {}",
      show(&r.report)
    );
    let left = scan(&lib);
    assert!(left.kinds.iter().all(|k| k.kind != kind), "{kind:?}: {left:?}");
    if !r.report.applied.is_empty() {
      undo::undo_batch(&lib, &r.report.batch).unwrap();
    }
    assert_eq!(files(&lib), before, "{kind:?}");
  }
}
