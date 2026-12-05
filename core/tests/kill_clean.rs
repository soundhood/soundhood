//! Kill-mid-write for "Clean up song files" and its undo (see `kill_write.rs` for how it works): the
//! process dies at one point inside the write path, and the next start finds every file whole, decides
//! the change that was in flight, and leaves no temp behind. Feature `fault-injection`.
#![cfg(feature = "fault-injection")]

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::ingest::fault::CRASH_ENV;
use soundhood_core::ingest::tagwrite::cleanup_orphans;
use soundhood_core::ingest::{clean_library, last_clean, undo, CleanOptions, JournalEntry, Kind};
use soundhood_core::manifest;
use soundhood_core::model::{Library, RelPath};
use soundhood_core::tags::{self, CleanKind};
use std::path::Path;
use std::process::{Command, Stdio};
use support::*;

const CHILD_ENV: &str = "SOUNDHOOD_CLEAN_CHILD";
const ROOT_ENV: &str = "SOUNDHOOD_CLEAN_ROOT";
/// The batch to undo; empty = clean.
const UNDO_ENV: &str = "SOUNDHOOD_CLEAN_UNDO";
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
fn clean_child() {
  if std::env::var(CHILD_ENV).as_deref() != Ok("1") {
    return;
  }
  let lib = lib_at(Path::new(&std::env::var(ROOT_ENV).unwrap()));
  let batch = std::env::var(UNDO_ENV).unwrap_or_default();
  if batch.is_empty() {
    clean(&lib);
  } else {
    let _ = undo::undo_batch(&lib, &batch);
  }
  std::process::exit(NOT_CRASHED);
}

fn clean(lib: &Library) -> usize {
  let opts = CleanOptions {
    kinds: CleanKind::ALL.to_vec(),
    ..CleanOptions::default()
  };
  let r = clean_library(lib, &opts, &|_, _| {}, &|| false).unwrap();
  assert!(r.report.failed.is_empty(), "{}", show(&r.report));
  r.report.applied.len()
}

fn crash(lib: &Library, undo: &str, point: &str) {
  let status = Command::new(std::env::current_exe().unwrap())
    .args(["clean_child", "--exact", "--ignored", "--test-threads=1"])
    .env(CHILD_ENV, "1")
    .env(ROOT_ENV, &lib.root)
    .env(UNDO_ENV, undo)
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

fn dirty(lib: &Library) -> Vec<RelPath> {
  let all = soundhood_core::fs::scan(&lib.root).unwrap();
  all
    .into_iter()
    .map(|f| f.rel)
    .filter(|r| !tags::extras(&lib.abs(r)).unwrap().extras.is_empty())
    .collect()
}

fn last_entry(lib: &Library) -> JournalEntry {
  entries(lib).into_iter().rfind(|e| e.kind == Kind::Clean).unwrap()
}

/// The first dirty file is the one in flight when the run dies.
#[test]
fn a_clean_up_killed_anywhere_leaves_whole_files_and_can_be_run_again() {
  for point in POINTS {
    let (_d, lib, _) = fixture_lib(30, true);
    let before = manifest::build(&lib.root).unwrap();
    let todo = dirty(&lib);
    crash(&lib, "", point);
    let in_flight = last_entry(&lib);
    let first = in_flight.path_after.clone().unwrap();
    let happened = point == "after_replace";
    let now = manifest::build(&lib.root).unwrap();
    assert_eq!(now == before, !happened, "{point}");

    cleanup_orphans(&lib).unwrap();
    assert!(temps(&lib.root).is_empty(), "{point}: a temp is left");
    let e = last_entry(&lib);
    assert_eq!(e.committed, happened, "{point}");
    if happened {
      assert_eq!(e.source, "recovery");
      let last = last_clean(&lib).unwrap().expect("what happened can be undone");
      assert_eq!((last.batch.as_str(), last.count), (e.batch.as_str(), 1));
      assert!(tags::extras(&lib.abs(&first)).unwrap().extras.is_empty());
    } else {
      assert_eq!(
        e.note.as_deref(),
        Some("not applied: interrupted before the change"),
        "{point}"
      );
      assert!(last_clean(&lib).unwrap().is_none(), "{point}");
    }
    // A second start has nothing left to decide.
    let lines = entries(&lib);
    cleanup_orphans(&lib).unwrap();
    assert_eq!(entries(&lib), lines);

    let rest = clean(&lib);
    assert_eq!(rest, todo.len() - usize::from(happened), "{point}");
    assert!(dirty(&lib).is_empty());
    while let Some(last) = last_clean(&lib).unwrap() {
      undo::undo_batch(&lib, &last.batch).unwrap();
    }
    assert_eq!(manifest::build(&lib.root).unwrap(), before, "{point}: all back");
  }
}

#[test]
fn an_undo_killed_anywhere_can_be_run_again_to_the_end() {
  for point in POINTS {
    let (_d, lib, _) = fixture_lib(30, true);
    let before = manifest::build(&lib.root).unwrap();
    let cleaned = clean(&lib);
    let batch = last_clean(&lib).unwrap().unwrap().batch;
    let after = manifest::build(&lib.root).unwrap();
    crash(&lib, &batch, point);
    let happened = point == "after_replace";
    let now = manifest::build(&lib.root).unwrap();
    assert_eq!(now == after, !happened, "{point}");

    cleanup_orphans(&lib).unwrap();
    assert!(temps(&lib.root).is_empty(), "{point}: a temp is left");
    assert_eq!(last_entry(&lib).committed, happened);
    let left = last_clean(&lib).unwrap().expect("still offered");
    assert_eq!(
      (left.batch.as_str(), left.count),
      (batch.as_str(), cleaned - usize::from(happened)),
      "{point}"
    );
    let u = undo::undo_batch(&lib, &batch).unwrap();
    assert_eq!(u.applied.len(), left.count, "{point}: {}", show(&u));
    assert!(u.skipped.is_empty(), "{point}: {}", show(&u));
    assert_eq!(manifest::build(&lib.root).unwrap(), before, "{point}: all back");
    assert!(last_clean(&lib).unwrap().is_none());
  }
}
