//! Kill-mid-write for "Enrich songs" and its undo (see `kill_write.rs` for how it works): the process dies at
//! one point inside the write path, and the next start finds every file whole, decides the change that was
//! in flight, and leaves no temp behind. Feature `fault-injection`.
#![cfg(feature = "fault-injection")]

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::fixtures::FixtureReport;
use soundhood_core::genres::GenreTag;
use soundhood_core::ingest::fault::CRASH_ENV;
use soundhood_core::ingest::tagwrite::{apply, cleanup_orphans, ApplyOptions};
use soundhood_core::ingest::{
  enrich_songs, last_enrich, look_at_songs, undo, EnrichOptions, EnrichReport, GenreWrite, JournalEntry, Kind,
  NewLyrics, Op, SongChange, YearWrite, ENRICH_SOURCE,
};
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags;
use std::path::Path;
use std::process::{Command, Stdio};
use support::*;

const CHILD_ENV: &str = "SOUNDHOOD_ENRICH_CHILD";
const ROOT_ENV: &str = "SOUNDHOOD_ENRICH_ROOT";
/// What is written: "tags" or "lyrics"; or the batch to undo.
const WHAT_ENV: &str = "SOUNDHOOD_ENRICH_WHAT";
const SONGS_ENV: &str = "SOUNDHOOD_ENRICH_SONGS";
const NOT_CRASHED: i32 = 3;

const LRC: &str = "[00:01.00]One line\n[00:02.00]Another line";
const INTERRUPTED: &str = "not applied: interrupted before the change";

const TAG_POINTS: [&str; 5] = [
  "after_preimage",
  "after_tmp_write",
  "after_verify",
  "after_ready",
  "after_replace",
];
/// `after_link` is inside the unix no-replace rename.
const LYRICS_POINTS: &[&str] = if cfg!(unix) {
  &[
    "after_preimage",
    "after_tmp_write",
    "after_verify",
    "after_link",
    "after_replace",
  ]
} else {
  &["after_preimage", "after_tmp_write", "after_verify", "after_replace"]
};

#[test]
#[ignore = "helper: the kill tests run it as a child process"]
fn enrich_child() {
  if std::env::var(CHILD_ENV).as_deref() != Ok("1") {
    return;
  }
  let lib = lib_at(Path::new(&std::env::var(ROOT_ENV).unwrap()));
  let what = std::env::var(WHAT_ENV).unwrap();
  let songs: Vec<RelPath> = std::env::var(SONGS_ENV).unwrap().split('\n').map(rel).collect();
  match what.as_str() {
    "tags" | "lyrics" => {
      write(&lib, &songs, &what);
    }
    batch => {
      let _ = undo::undo_batch(&lib, batch);
    }
  }
  std::process::exit(NOT_CRASHED);
}

fn write(lib: &Library, songs: &[RelPath], what: &str) -> EnrichReport {
  let look = look_at_songs(lib, Some(songs), &|| Ok(Vec::new()), &|_, _| {}, &|| false).unwrap();
  let mut todo: Vec<SongChange> = look
    .songs
    .into_iter()
    .map(|seen| SongChange {
      genre: (what == "tags" && seen.genre_tag != GenreTag::Real).then(|| GenreWrite {
        genre: "Rock".to_string(),
        replace: false,
      }),
      seen,
      names: None,
      year: (what == "tags").then_some(YearWrite {
        year: 1998,
        replace: false,
      }),
      album: None,
      lyrics: (what == "lyrics").then(|| NewLyrics::Timed(LRC.into())),
    })
    .collect();
  // What a lookup would not propose again: the song that has it already.
  todo.retain(|c| {
    if what == "tags" {
      c.seen.year.is_empty()
    } else {
      !c.seen.has_lyrics
    }
  });
  enrich_songs(lib, &todo, &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap()
}

fn crash(lib: &Library, songs: &[RelPath], what: &str, point: &str) {
  let names: Vec<&str> = songs.iter().map(RelPath::as_str).collect();
  let status = Command::new(std::env::current_exe().unwrap())
    .args(["enrich_child", "--exact", "--ignored", "--test-threads=1"])
    .env(CHILD_ENV, "1")
    .env(ROOT_ENV, &lib.root)
    .env(WHAT_ENV, what)
    .env(SONGS_ENV, names.join("\n"))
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

/// Three songs without a year and without lyrics.
fn library() -> (tempfile::TempDir, Library, Vec<RelPath>) {
  let (d, lib, fixture): (_, _, FixtureReport) = fixture_lib(30, true);
  let songs: Vec<RelPath> = ["m4a", "mp3", "flac"]
    .iter()
    .map(|x| track_with_ext(&fixture, x))
    .collect();
  let clear = |r: &RelPath| Op::WriteTags {
    rel: r.clone(),
    changes: TagSet {
      year: Some(String::new()),
      ..TagSet::default()
    },
  };
  apply(&lib, songs.iter().map(clear).collect(), &ApplyOptions::default());
  let mut sorted = songs;
  sorted.sort();
  (d, lib, sorted)
}

fn lrc_of(r: &RelPath) -> RelPath {
  rel(&format!("{}.lrc", r.as_str().rsplit_once('.').unwrap().0))
}

fn last_entry(lib: &Library) -> JournalEntry {
  entries(lib).into_iter().rfind(|e| e.kind != Kind::Cleanup).unwrap()
}

fn years(lib: &Library, songs: &[RelPath]) -> Vec<String> {
  songs.iter().map(|r| tags::read(&lib.abs(r)).unwrap().year).collect()
}

/// After the crash: the next start decides, once, and leaves nothing behind.
fn restart(lib: &Library, point: &str, happened: bool) {
  cleanup_orphans(lib).unwrap();
  assert!(temps(&lib.root).is_empty(), "{point}: a temp is left");
  let e = last_entry(lib);
  assert_eq!(e.committed, happened, "{point}: {:?}", e.note);
  if !happened {
    assert_eq!(e.note.as_deref(), Some(INTERRUPTED), "{point}");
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
fn a_year_killed_anywhere_leaves_whole_files_and_can_be_run_again() {
  for point in TAG_POINTS {
    let (_d, lib, songs) = library();
    let first = read_bytes(&lib, &songs[0]);
    crash(&lib, &songs, "tags", point);
    let happened = point == "after_replace";
    assert_eq!(read_bytes(&lib, &songs[0]) == first, !happened, "{point}");
    restart(&lib, point, happened);
    assert_eq!(
      years(&lib, &songs),
      [if happened { "1998" } else { "" }, "", ""],
      "{point}"
    );
    if happened {
      // It stays part of its enrichment, so its undo finds it.
      assert_eq!(last_entry(&lib).source, ENRICH_SOURCE);
      assert_eq!(last_enrich(&lib).unwrap().unwrap().count, 1);
    } else {
      assert!(last_enrich(&lib).unwrap().is_none(), "{point}");
    }
    let rest = write(&lib, &songs, "tags");
    assert_eq!(rest.enriched.len(), 3 - usize::from(happened), "{point}");
    while let Some(last) = last_enrich(&lib).unwrap() {
      undo::undo_batch(&lib, &last.batch).unwrap();
    }
    assert_eq!(years(&lib, &songs), ["", "", ""], "{point}: all back");
  }
}

#[test]
fn a_lyrics_file_killed_anywhere_is_there_whole_or_not_at_all() {
  for point in LYRICS_POINTS {
    let (_d, lib, songs) = library();
    let before: Vec<Vec<u8>> = songs.iter().map(|r| read_bytes(&lib, r)).collect();
    crash(&lib, &songs, "lyrics", point);
    // Inside the unix rename both names are on the one file: the lyrics are there.
    let happened = matches!(*point, "after_replace" | "after_link");
    let words = format!("[re:lrclib.net]\n{LRC}\n").into_bytes();
    let at = lib.abs(&lrc_of(&songs[0]));
    assert_eq!(std::fs::read(&at).ok(), happened.then(|| words.clone()), "{point}");
    restart(&lib, point, happened);
    assert_eq!(std::fs::read(&at).ok(), happened.then_some(words), "{point}");
    let now: Vec<Vec<u8>> = songs.iter().map(|r| read_bytes(&lib, r)).collect();
    assert_eq!(now, before, "{point}: no song was touched");
    let rest = write(&lib, &songs, "lyrics");
    assert_eq!(rest.enriched.len(), 3 - usize::from(happened), "{point}");
    while let Some(last) = last_enrich(&lib).unwrap() {
      undo::undo_batch(&lib, &last.batch).unwrap();
    }
    for r in &songs {
      assert!(!lib.abs(&lrc_of(r)).exists(), "{point}: all back");
    }
  }
}

/// Something else landed in the place between the crash and the next start: it is not taken for the app's.
#[test]
fn another_file_in_the_place_is_never_taken_for_the_one_in_flight() {
  let (_d, lib, songs) = library();
  crash(&lib, &songs, "lyrics", "after_verify");
  let at = lib.abs(&lrc_of(&songs[0]));
  std::fs::write(&at, b"theirs").unwrap();
  cleanup_orphans(&lib).unwrap();
  let e = last_entry(&lib);
  assert!(!e.committed);
  assert_eq!(
    e.note.as_deref(),
    Some("not applied: interrupted, and the change is not on disk")
  );
  assert_eq!(std::fs::read(&at).unwrap(), b"theirs");
  assert!(temps(&lib.root).is_empty());
  assert!(last_enrich(&lib).unwrap().is_none());
}

#[test]
fn an_undo_killed_anywhere_can_be_run_again_to_the_end() {
  let lyrics_undo = ["after_preimage", "after_replace"];
  let cases = TAG_POINTS
    .iter()
    .map(|p| ("tags", *p))
    .chain(lyrics_undo.iter().map(|p| ("lyrics", *p)));
  for (what, point) in cases {
    let (_d, lib, songs) = library();
    let batch = write(&lib, &songs, what).report.batch;
    crash(&lib, &songs, &batch, point);
    let happened = point == "after_replace";
    restart(&lib, point, happened);
    let left = last_enrich(&lib).unwrap().expect("still offered");
    assert_eq!(
      (left.batch.as_str(), left.count),
      (batch.as_str(), 3 - usize::from(happened)),
      "{what} {point}"
    );
    let u = undo::undo_batch(&lib, &batch).unwrap();
    assert_eq!(u.applied.len(), left.count, "{what} {point}: {}", show(&u));
    assert_eq!(years(&lib, &songs), ["", "", ""], "{what} {point}");
    assert!(songs.iter().all(|r| !lib.abs(&lrc_of(r)).exists()), "{what} {point}");
    assert!(last_enrich(&lib).unwrap().is_none());
  }
}
