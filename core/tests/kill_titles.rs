//! Kill-mid-write for titles, in a clean-up and after a download, and for their undo (see `kill_write.rs` for how it
//! works): the process dies at one point inside the write path, and the next start finds every file whole, decides the
//! change that was in flight, and leaves no temp behind. Feature `fault-injection`.
#![cfg(feature = "fault-injection")]

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::ingest::fault::CRASH_ENV;
use soundhood_core::ingest::tagwrite::{apply, cleanup_orphans, ApplyOptions};
use soundhood_core::ingest::{
  clean_library, correct_new_titles, last_clean, new_titles, scan_extras, undo, CleanOptions, JournalEntry, Kind, Op,
  DOWNLOAD_SOURCE, TITLES_SOURCE,
};
use soundhood_core::manifest;
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags::{self, CleanKind};
use std::path::Path;
use std::process::{Command, Stdio};
use support::*;

const CHILD_ENV: &str = "SOUNDHOOD_TITLES_CHILD";
const ROOT_ENV: &str = "SOUNDHOOD_TITLES_ROOT";
/// "titles", "both" (titles and extras), "download"; or the batch to undo.
const WHAT_ENV: &str = "SOUNDHOOD_TITLES_WHAT";
const NOT_CRASHED: i32 = 3;

const POINTS: [&str; 5] = [
  "after_preimage",
  "after_tmp_write",
  "after_verify",
  "after_ready",
  "after_replace",
];

#[test]
#[ignore = "helper: the kill tests run it as a child process"]
fn titles_child() {
  if std::env::var(CHILD_ENV).as_deref() != Ok("1") {
    return;
  }
  let lib = lib_at(Path::new(&std::env::var(ROOT_ENV).unwrap()));
  match std::env::var(WHAT_ENV).unwrap().as_str() {
    what @ ("titles" | "both" | "download") => {
      write(&lib, what);
    }
    batch => {
      let _ = undo::undo_batch(&lib, batch);
    }
  }
  std::process::exit(NOT_CRASHED);
}

/// The songs whose title is a video's.
fn videos(lib: &Library) -> Vec<RelPath> {
  let all = soundhood_core::fs::scan(&lib.root).unwrap();
  let songs = all.into_iter().map(|f| f.rel);
  songs
    .filter(|r| tags::read(&lib.abs(r)).unwrap().title.contains(" - "))
    .collect()
}

/// How many titles were written.
fn write(lib: &Library, what: &str) -> usize {
  if what == "download" {
    let r = correct_new_titles(lib, &new_titles(lib, &videos(lib), &[]).unwrap());
    assert!(r.report.failed.is_empty(), "{}", show(&r.report));
    return r.titles.len();
  }
  let found = scan_extras(lib, &|_, _| {}, &|| false).unwrap().titles;
  let opts = CleanOptions {
    kinds: if what == "both" {
      CleanKind::ALL.to_vec()
    } else {
      Vec::new()
    },
    titles: found.iter().map(|p| p.change().unwrap()).collect(),
    ..CleanOptions::default()
  };
  let r = clean_library(lib, &opts, &|_, _| {}, &|| false).unwrap();
  assert!(r.report.failed.is_empty(), "{}", show(&r.report));
  r.titles.len()
}

fn crash(lib: &Library, what: &str, point: &str) {
  let status = Command::new(std::env::current_exe().unwrap())
    .args(["titles_child", "--exact", "--ignored", "--test-threads=1"])
    .env(CHILD_ENV, "1")
    .env(ROOT_ENV, &lib.root)
    .env(WHAT_ENV, what)
    .env(CRASH_ENV, point)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .unwrap();
  assert!(
    !status.success() && status.code() != Some(NOT_CRASHED) && status.code() != Some(101),
    "the child should have died at {point}, got {status:?}"
  );
}

/// Five songs, one per format, with a video's title and link.
fn library() -> (tempfile::TempDir, Library) {
  let (d, lib, fixture) = fixture_lib(30, false);
  for ext in ["m4a", "mp3", "flac", "opus", "ogg"] {
    let r = track_with_ext(&fixture, ext);
    let t = tags::read(&lib.abs(&r)).unwrap();
    let changes = TagSet {
      title: Some(format!("{} - {}", t.artist, t.title)),
      comment: Some("https://www.youtube.com/watch?v=AbCdEfGhIjK".into()),
      ..TagSet::default()
    };
    let opts = ApplyOptions {
      source: "test".into(),
      ..ApplyOptions::default()
    };
    let report = apply(
      &lib,
      vec![Op::WriteTags {
        rel: r.clone(),
        changes,
      }],
      &opts,
    );
    assert_eq!(report.applied.len(), 1, "{}", show(&report));
    age(&lib.abs(&r));
  }
  (d, lib)
}

fn last_entry(lib: &Library) -> JournalEntry {
  entries(lib).into_iter().rfind(|e| e.kind != Kind::Cleanup).unwrap()
}

/// After the crash: the next start decides, once, and leaves nothing behind.
fn restart(lib: &Library, point: &str, happened: bool) {
  cleanup_orphans(lib).unwrap();
  assert!(temps(&lib.root).is_empty(), "{point}: a temp is left");
  let e = last_entry(lib);
  assert_eq!(e.committed, happened, "{point}: {:?}", e.note);
  if !happened {
    assert_eq!(
      e.note.as_deref(),
      Some("not applied: interrupted before the change"),
      "{point}"
    );
  }
  let lines = entries(lib);
  cleanup_orphans(lib).unwrap();
  assert_eq!(
    entries(lib),
    lines,
    "{point}: a second start has nothing left to decide"
  );
}

#[test]
fn a_title_killed_anywhere_leaves_whole_files_and_can_be_run_again() {
  for (what, source) in [
    ("titles", TITLES_SOURCE),
    ("both", TITLES_SOURCE),
    ("download", DOWNLOAD_SOURCE),
  ] {
    for point in POINTS {
      let (_d, lib) = library();
      let before = manifest::build(&lib.root).unwrap();
      crash(&lib, what, point);
      let happened = point == "after_replace";
      let now = manifest::build(&lib.root).unwrap();
      assert_eq!(now == before, !happened, "{what} {point}");
      restart(&lib, point, happened);
      assert_eq!(
        videos(&lib).len(),
        5 - usize::from(happened),
        "{what} {point}: whole files"
      );
      let e = last_entry(&lib);
      assert_eq!(
        (e.kind, e.source.as_str()),
        (Kind::Tags, source),
        "{what} {point}: it stays part of its run"
      );
      if happened {
        // Nobody typed it: the next look does not take it for the user's own, and Undo finds it.
        assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, e.batch);
        assert_eq!(last_clean(&lib).unwrap().is_some(), what != "download", "{what}");
      }
      assert_eq!(write(&lib, what), 5 - usize::from(happened), "{what} {point}");
      let ours = entries(&lib)
        .into_iter()
        .filter(|e| e.source != "test" && e.committed && e.kind != Kind::Cleanup);
      let mut batches: Vec<String> = ours.map(|e| e.batch).collect();
      batches.dedup();
      for batch in batches.iter().rev() {
        let u = undo::undo_batch(&lib, batch).unwrap();
        assert!(
          u.skipped.is_empty() && u.failed.is_empty(),
          "{what} {point}: {}",
          show(&u)
        );
      }
      assert_eq!(
        manifest::build(&lib.root).unwrap(),
        before,
        "{what} {point}: all back, byte for byte"
      );
    }
  }
}

/// The last song has two entries, its title and its extras: whichever the undo dies in, the rest goes back later.
#[test]
fn an_undo_killed_anywhere_can_be_run_again_to_the_end() {
  for what in ["titles", "both"] {
    for point in POINTS {
      let (_d, lib) = library();
      let before = manifest::build(&lib.root).unwrap();
      write(&lib, what);
      let batch = last_clean(&lib).unwrap().unwrap();
      let after = manifest::build(&lib.root).unwrap();
      crash(&lib, &batch.batch, point);
      let happened = point == "after_replace";
      let now = manifest::build(&lib.root).unwrap();
      assert_eq!(now == after, !happened, "{what} {point}");
      restart(&lib, point, happened);
      let left = last_clean(&lib).unwrap().expect("still offered");
      // Of a song with both only the extras are back: it still counts.
      let gone = usize::from(happened && what == "titles");
      assert_eq!(
        (&left.batch, left.count),
        (&batch.batch, batch.count - gone),
        "{what} {point}"
      );
      let u = undo::undo_batch(&lib, &batch.batch).unwrap();
      assert_eq!(u.applied.len(), left.count, "{what} {point}: {}", show(&u));
      assert!(
        u.skipped.is_empty() && u.failed.is_empty(),
        "{what} {point}: {}",
        show(&u)
      );
      assert_eq!(manifest::build(&lib.root).unwrap(), before, "{what} {point}: all back");
      assert!(last_clean(&lib).unwrap().is_none());
    }
  }
}
