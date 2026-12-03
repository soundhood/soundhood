//! Kill-mid-write for playlist covers, their undo and the old cover a new playlist replaces (see `kill_write.rs` for
//! how it works), and what another device's cover landing at the last moment does. Feature `fault-injection`.
#![cfg(feature = "fault-injection")]

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::ingest::fault::{self, CRASH_ENV};
use soundhood_core::ingest::tagwrite::{apply, cleanup_orphans, ApplyOptions};
use soundhood_core::ingest::{undo, BatchReport, JournalEntry, Kind, NewCover, Op};
use soundhood_core::model::Library;
use soundhood_core::playlist;
use soundhood_core::playlist::covers::{key, CoverFile};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use support::*;

const CHILD_ENV: &str = "SOUNDHOOD_COVER_CHILD";
const ROOT_ENV: &str = "SOUNDHOOD_COVER_ROOT";
/// What the child does: "picture", "mix", "create", "create-file"; "list <batch>" or "cover <batch>" (the crash is set
/// up right before that file of the undo goes in place or away); or the batch to undo.
const WHAT_ENV: &str = "SOUNDHOOD_COVER_WHAT";
const NOT_CRASHED: i32 = 3;
const INTERRUPTED: &str = "not applied: interrupted before the change";

/// `after_link` is inside the unix no-replace rename.
const POINTS: &[&str] = if cfg!(unix) {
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

fn jpeg(shade: u8) -> Vec<u8> {
  let mut out = std::io::Cursor::new(Vec::new());
  image::RgbImage::from_pixel(96, 96, image::Rgb([shade, 200, 90]))
    .write_to(&mut out, image::ImageFormat::Jpeg)
    .unwrap();
  out.into_inner()
}

fn one(lib: &Library, op: Op) -> BatchReport {
  apply(lib, vec![op], &ApplyOptions::default())
}

fn cover(cover: NewCover) -> Op {
  Op::PlaylistCover {
    name: "Focus".into(),
    cover,
  }
}

fn create() -> Op {
  Op::PlaylistCreate { name: "Focus".into() }
}

fn paint(lib: &Library, shade: u8) -> String {
  let rep = one(lib, cover(NewCover::Picture(jpeg(shade))));
  assert_eq!(rep.applied.len(), 1, "{}", show(&rep));
  rep.batch
}

fn list_file(lib: &Library) -> PathBuf {
  lib.root.join("_Playlists").join("Focus.m3u8")
}

#[test]
#[ignore = "helper: the kill tests run it as a child process"]
fn cover_child() {
  if std::env::var(CHILD_ENV).as_deref() != Ok("1") {
    return;
  }
  let lib = lib_at(Path::new(&std::env::var(ROOT_ENV).unwrap()));
  match std::env::var(WHAT_ENV).unwrap().as_str() {
    "picture" => drop(one(&lib, cover(NewCover::Picture(jpeg(2))))),
    "mix" => drop(one(&lib, cover(NewCover::Mix))),
    "create" => drop(one(&lib, create())),
    // The crash is set up once the old cover is replaced, so it comes in the playlist's own write.
    "create-file" => {
      let point = std::env::var(CRASH_ENV).unwrap();
      std::env::remove_var(CRASH_ENV);
      fault::once_at("before_replace", &list_file(&lib), move || {
        std::env::set_var(CRASH_ENV, point)
      });
      one(&lib, create());
    }
    later if later.contains(' ') => {
      let (what, batch) = later.split_once(' ').unwrap();
      let point = std::env::var(CRASH_ENV).unwrap();
      std::env::remove_var(CRASH_ENV);
      let at = if what == "list" { list_file(&lib) } else { dir(&lib) };
      fault::once_at("before_replace", &at, move || std::env::set_var(CRASH_ENV, point));
      drop(undo::undo_batch(&lib, batch));
    }
    batch => drop(undo::undo_batch(&lib, batch)),
  }
  std::process::exit(NOT_CRASHED);
}

fn crash(lib: &Library, what: &str, point: &str) {
  let status = Command::new(std::env::current_exe().unwrap())
    .args(["cover_child", "--exact", "--ignored", "--test-threads=1"])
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
    "{what}: the child should have died at {point}, got {status:?}"
  );
}

fn dir(lib: &Library) -> PathBuf {
  lib.root.join("_Playlists").join("_covers")
}

/// Every cover file (of the exact shape) with its bytes.
fn files(lib: &Library) -> BTreeMap<String, Vec<u8>> {
  let rd = std::fs::read_dir(dir(lib)).into_iter().flatten().flatten();
  rd.map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
    .filter(|(n, _)| CoverFile::parse(n).is_some())
    .map(|(n, p)| (n, std::fs::read(p).unwrap()))
    .collect()
}

fn shown(lib: &Library) -> Option<Vec<u8>> {
  let mut all = [soundhood_core::PlaylistFile {
    name: "Focus".into(),
    entries: vec![],
    cover: None,
  }];
  playlist::covers::fill(&lib.root, &mut all);
  let [focus] = all;
  Some(playlist::covers::picture(&lib.root, &focus.cover?).unwrap())
}

fn last_entry(lib: &Library) -> JournalEntry {
  entries(lib).into_iter().rfind(|e| e.kind != Kind::Cleanup).unwrap()
}

/// After the crash: the next start decides, once, and leaves nothing behind.
fn restart(lib: &Library, what: &str, happened: bool) {
  cleanup_orphans(lib).unwrap();
  assert!(temps(&lib.root).is_empty(), "{what}: a temp is left");
  let e = last_entry(lib);
  assert_eq!(e.committed, happened, "{what}: {:?}", e.note);
  if !happened {
    assert_eq!(e.note.as_deref(), Some(INTERRUPTED), "{what}");
  }
  let lines = entries(lib);
  cleanup_orphans(lib).unwrap();
  assert_eq!(entries(lib), lines, "{what}: a second start has nothing left to decide");
}

fn undo_all(lib: &Library) {
  while let Some(last) = undo::last_change(lib).unwrap() {
    let u = undo::undo_batch(lib, &last.batch).unwrap();
    assert!(
      u.failed.is_empty() && u.skipped.is_empty(),
      "{}: {}",
      last.label,
      show(&u)
    );
  }
}

#[test]
fn a_cover_killed_anywhere_is_there_whole_or_not_at_all() {
  for what in ["picture", "mix"] {
    for point in POINTS {
      let (_d, lib, _) = fixture_lib(6, false);
      paint(&lib, 1);
      let before = files(&lib);
      let at = format!("{what} {point}");
      crash(&lib, what, point);
      // Inside the unix rename both names are on the one file: the cover is there.
      let happened = matches!(*point, "after_replace" | "after_link");
      let after = if what == "mix" { None } else { Some(jpeg(2)) };
      let want = if happened { after } else { Some(jpeg(1)) };
      assert_eq!(shown(&lib), want, "{at}");
      restart(&lib, &at, happened);
      assert_eq!(shown(&lib), want, "{at}");
      let now = files(&lib);
      assert_eq!(now.len(), before.len() + usize::from(happened), "{at}");
      assert!(
        before.iter().all(|(n, b)| now.get(n) == Some(b)),
        "{at}: the earlier file"
      );
      if happened {
        assert_eq!(
          undo::last_change(&lib).unwrap().unwrap().batch,
          last_entry(&lib).batch,
          "{at}"
        );
      }
      undo_all(&lib);
      assert_eq!(shown(&lib), None, "{at}: all back");
    }
  }
}

/// The very first cover: the folder is made in the same write.
#[test]
fn the_first_cover_killed_anywhere_leaves_no_half_folder() {
  for point in POINTS {
    let (_d, lib, _) = fixture_lib(6, false);
    crash(&lib, "picture", point);
    let happened = matches!(*point, "after_replace" | "after_link");
    restart(&lib, point, happened);
    assert_eq!(shown(&lib), happened.then(|| jpeg(2)), "{point}");
    // The marker is made with the folder, before any picture is in it.
    assert_eq!(dir(&lib).join(".nomedia").exists(), dir(&lib).exists(), "{point}");
    paint(&lib, 3);
    assert_eq!(shown(&lib), Some(jpeg(3)), "{point}");
    undo_all(&lib);
    assert_eq!(shown(&lib), None, "{point}");
  }
}

#[test]
fn an_undo_killed_anywhere_can_be_run_again() {
  for what in ["picture", "mix"] {
    for point in POINTS {
      let (_d, lib, _) = fixture_lib(6, false);
      paint(&lib, 1);
      let op = match what {
        "mix" => cover(NewCover::Mix),
        _ => cover(NewCover::Picture(jpeg(2))),
      };
      let batch = one(&lib, op).batch;
      let before = files(&lib);
      let at = format!("undo {what} {point}");
      crash(&lib, &batch, point);
      let happened = matches!(*point, "after_replace" | "after_link");
      restart(&lib, &at, happened);
      let now = files(&lib);
      assert!(
        before.iter().all(|(n, b)| now.get(n) == Some(b)),
        "{at}: nothing taken away"
      );
      if happened {
        assert_eq!(last_entry(&lib).source, format!("undo:{batch}"), "{at}");
        assert!(undo::undo_batch(&lib, &batch).is_err(), "{at}: undone already");
      } else {
        let u = undo::undo_batch(&lib, &batch).unwrap();
        assert_eq!(u.applied.len(), 1, "{at}: {}", show(&u));
      }
      assert_eq!(shown(&lib), Some(jpeg(1)), "{at}");
    }
  }
}

/// A new playlist of a name that had a picture: wherever the app dies, the new playlist is never there with the old
/// picture, and undoing what is on record brings the picture back.
#[test]
fn a_new_playlist_killed_anywhere_never_shows_the_old_picture() {
  let inside = ["after_replace"];
  let cases = POINTS
    .iter()
    .map(|p| ("create", *p))
    .chain(inside.iter().map(|p| ("create-file", *p)));
  for (what, point) in cases {
    let (_d, lib, _) = fixture_lib(6, false);
    paint(&lib, 1);
    let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
    let at = format!("{what} {point}");
    crash(&lib, what, point);
    let made = what == "create-file";
    let reset = made || matches!(point, "after_replace" | "after_link");
    assert_eq!(list_file(&lib).exists(), made, "{at}");
    assert_eq!(shown(&lib).is_none(), reset, "{at}");
    restart(&lib, &at, reset);
    if reset {
      let last = undo::last_change(&lib).unwrap().unwrap();
      assert_eq!(last.count, 1, "{at}");
      let want = if made {
        "Created playlist Focus"
      } else {
        "Set the cover of Focus to the default mix"
      };
      assert_eq!(last.label, want, "{at}");
      let u = undo::undo_batch(&lib, &last.batch).unwrap();
      assert!(u.failed.is_empty() && u.skipped.is_empty(), "{at}: {}", show(&u));
    }
    let u = undo::undo_batch(&lib, &gone).unwrap();
    assert!(u.failed.is_empty() && u.skipped.is_empty(), "{at}: {}", show(&u));
    assert_eq!(shown(&lib), Some(jpeg(1)), "{at}: the old playlist with its picture");
    assert!(list_file(&lib).exists(), "{at}");
  }
}

/// Where the undo of a new playlist that took a picture's place can die: in the delete of the playlist (a batch, or
/// "list" for what comes after its own file), or in the picture's way back.
const UNDO_OF_A_NEW_ONE: &[(&str, &str)] = &[
  ("", "after_preimage"),
  ("", "after_replace"),
  // The playlist's own pre-image is behind it: this is the cover's.
  ("list ", "after_preimage"),
  ("", "after_tmp_write"),
  ("", "after_verify"),
  #[cfg(unix)]
  ("cover ", "after_link"),
  ("cover ", "after_replace"),
];

#[test]
fn undoing_a_new_playlist_killed_anywhere_brings_the_old_picture_back() {
  for again in [true, false] {
    for (step, point) in UNDO_OF_A_NEW_ONE {
      let (_d, lib, _) = fixture_lib(6, false);
      paint(&lib, 1);
      let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
      let made = one(&lib, create()).batch;
      let at = format!("{step}{point}, again {again}");
      crash(&lib, &format!("{step}{made}"), point);
      cleanup_orphans(&lib).unwrap();
      assert!(temps(&lib.root).is_empty(), "{at}");
      let before_the_list = step.is_empty() && *point == "after_preimage";
      assert_eq!(list_file(&lib).exists(), before_the_list, "{at}");
      let whole = *step == "cover ";
      assert_eq!(shown(&lib), whole.then(|| jpeg(1)), "{at}");
      if again || before_the_list {
        // Run again, it does what it did not get to, and nothing twice.
        match undo::undo_batch(&lib, &made) {
          Ok(u) => {
            assert!(!whole, "{at}: {}", show(&u));
            let good = u.applied.len() == 1 && u.failed.is_empty() && u.skipped.is_empty();
            assert!(good, "{at}: {}", show(&u));
          }
          Err(e) => {
            assert!(whole, "{at}: {e}");
            assert_eq!(e.reason(), "this change was undone already");
          }
        }
        assert_eq!(shown(&lib), Some(jpeg(1)), "{at}");
        assert!(undo::undo_batch(&lib, &made).is_err(), "{at}");
      }
      // "Undo last change" goes on with the delete, and the playlist is back with its picture, either way.
      assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, gone, "{at}");
      let u = undo::undo_batch(&lib, &gone).unwrap();
      assert!(u.failed.is_empty() && u.skipped.is_empty(), "{at}: {}", show(&u));
      assert_eq!(shown(&lib), Some(jpeg(1)), "{at}");
      assert!(list_file(&lib).exists(), "{at}");
      undo_all(&lib);
      assert_eq!(shown(&lib), None, "{at}");
    }
  }
}

/// A write of the cover that fails is made good by running the undo again, or by the undo of the delete.
#[test]
fn a_picture_that_could_not_be_put_back_is_put_back_later() {
  for again in [true, false] {
    let (_d, lib, _) = fixture_lib(6, false);
    paint(&lib, 1);
    let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
    let made = one(&lib, create()).batch;
    let covers = dir(&lib);
    let there = covers.clone();
    // The hidden temp is taken away at the last moment.
    fault::once_at("before_replace", &covers, move || {
      for e in std::fs::read_dir(&there).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with(".soundhood-tmp-") {
          std::fs::remove_file(e.path()).unwrap();
        }
      }
    });
    let u = undo::undo_batch(&lib, &made).unwrap();
    assert!(u.failed[0].error.starts_with("cover not put back: "), "{}", show(&u));
    if again {
      let u = undo::undo_batch(&lib, &made).unwrap();
      assert!(u.applied.len() == 1 && u.failed.is_empty(), "{}", show(&u));
      assert_eq!(shown(&lib), Some(jpeg(1)));
    }
    let u = undo::undo_batch(&lib, &gone).unwrap();
    assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
    assert_eq!(shown(&lib), Some(jpeg(1)));
  }
}

/// "Make playlists from folders", its undo cut off: run again, it takes back the rest, pictures and all.
#[test]
fn undoing_many_new_playlists_can_go_on_after_a_crash() {
  let (_d, lib, _) = fixture_lib(20, false);
  let first = one(&lib, Op::PlaylistsFromFolders).batch;
  let made = entries(&lib).into_iter().filter(|e| e.batch == first);
  let names: Vec<String> = made.map(|e| e.playlists_touched[0].name.clone()).collect();
  assert!(names.len() > 2, "{names:?}");
  let shade = |i: usize| u8::try_from(i).unwrap() + 10;
  for (i, name) in names.iter().enumerate() {
    let cover = NewCover::Picture(jpeg(shade(i)));
    let name = name.clone();
    one(
      &lib,
      Op::PlaylistCover {
        name: name.clone(),
        cover,
      },
    );
    one(&lib, Op::PlaylistDelete { name });
  }
  let made = one(&lib, Op::PlaylistsFromFolders).batch;
  // The last one made is the first to go: its playlist is in the bin, its picture is not back.
  crash(&lib, &made, "after_tmp_write");
  cleanup_orphans(&lib).unwrap();
  let u = undo::undo_batch(&lib, &made).unwrap();
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
  assert_eq!(u.applied.len(), names.len(), "{}", show(&u));
  let of = |name: &String| soundhood_core::PlaylistFile {
    name: name.clone(),
    entries: vec![],
    cover: None,
  };
  let mut lists: Vec<_> = names.iter().map(of).collect();
  playlist::covers::fill(&lib.root, &mut lists);
  for (i, list) in lists.iter().enumerate() {
    let name = &list.name;
    assert!(!lib.root.join(format!("_Playlists/{name}.m3u8")).exists(), "{name}");
    let cover = list.cover.as_ref().expect(name);
    assert_eq!(
      playlist::covers::picture(&lib.root, cover).unwrap(),
      jpeg(shade(i)),
      "{name}"
    );
  }
  assert!(undo::undo_batch(&lib, &made).is_err(), "undone already");
}

/// A deleted playlist whose name has another one's cover now: that one was made, painted and taken back. The delete.
fn with_another_cover(lib: &Library) -> String {
  paint(lib, 1);
  let gone = one(lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
  let made = one(lib, create()).batch;
  paint(lib, 2);
  let u = undo::undo_batch(lib, &made).unwrap();
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
  assert_eq!(shown(lib), Some(jpeg(2)), "its own cover stands");
  gone
}

#[test]
fn undoing_a_delete_killed_anywhere_can_be_run_again() {
  let in_the_cover = POINTS.iter().map(|p| ("", *p));
  for (step, point) in in_the_cover.chain([("list ", "after_replace")]) {
    let (_d, lib, _) = fixture_lib(6, false);
    let gone = with_another_cover(&lib);
    let at = format!("{step}{point}");
    crash(&lib, &format!("{step}{gone}"), point);
    cleanup_orphans(&lib).unwrap();
    assert!(temps(&lib.root).is_empty(), "{at}");
    // The cover goes first, so the playlist is never there with another one's.
    let whole = step == "list ";
    let cover_is_back = whole || matches!(point, "after_replace" | "after_link");
    assert_eq!(list_file(&lib).exists(), whole, "{at}");
    assert_eq!(shown(&lib), Some(jpeg(if cover_is_back { 1 } else { 2 })), "{at}");
    if !whole {
      let u = undo::undo_batch(&lib, &gone).unwrap();
      let good = u.applied.len() == 1 && u.failed.is_empty() && u.skipped.is_empty();
      assert!(good, "{at}: {}", show(&u));
    }
    assert!(list_file(&lib).exists(), "{at}");
    assert_eq!(shown(&lib), Some(jpeg(1)), "{at}");
    assert!(undo::undo_batch(&lib, &gone).is_err(), "{at}: undone already");
  }
}

/// The playlist could not come back (another of its name landed at that moment): the cover is as it was, and the
/// delete is still a change that can be undone.
#[test]
fn a_delete_whose_undo_failed_is_not_taken_for_undone() {
  let (_d, lib, _) = fixture_lib(6, false);
  let gone = with_another_cover(&lib);
  // The other playlist's cover is undone too, so the delete is the last change left.
  let last = undo::last_change(&lib).unwrap().unwrap().batch;
  undo::undo_batch(&lib, &last).unwrap();
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, gone);
  let before = shown(&lib);
  let there = list_file(&lib);
  let theirs = there.clone();
  fault::once_at("before_rename", &there, move || {
    std::fs::write(theirs, "#EXTM3U\n").unwrap()
  });
  let u = undo::undo_batch(&lib, &gone).unwrap();
  assert!(u.applied.is_empty() && u.failed.is_empty(), "{}", show(&u));
  assert_eq!(shown(&lib), before);
  std::fs::remove_file(&there).unwrap();
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, gone);
  undo_all(&lib);
  assert_eq!(shown(&lib), None);
  assert!(list_file(&lib).exists());
}

/// Another file landed under the very name between the crash and the next start: not taken for the app's.
#[test]
fn another_file_in_the_place_is_never_taken_for_the_one_in_flight() {
  let (_d, lib, _) = fixture_lib(6, false);
  crash(&lib, "picture", "after_verify");
  let to = last_entry(&lib).path_after.unwrap();
  std::fs::write(lib.abs(&to), jpeg(8)).unwrap();
  cleanup_orphans(&lib).unwrap();
  let e = last_entry(&lib);
  assert!(!e.committed);
  assert_eq!(
    e.note.as_deref(),
    Some("not applied: interrupted, and the change is not on disk")
  );
  assert_eq!(std::fs::read(lib.abs(&to)).unwrap(), jpeg(8));
}

/// A newer cover of the other device.
fn land(dir: &Path, shade: u8) {
  let f = CoverFile {
    key: key("Focus"),
    time: 4_000_000_000_000,
    id: "0000beef".into(),
    mix: false,
  };
  std::fs::write(dir.join(f.name()), jpeg(shade)).unwrap();
}

#[test]
fn a_cover_that_arrives_at_the_last_moment_is_not_put_in_the_shade() {
  for what in ["picture", "mix", "undo"] {
    let (_d, lib, _) = fixture_lib(6, false);
    paint(&lib, 1);
    let batch = paint(&lib, 3);
    let covers = dir(&lib);
    let there = covers.clone();
    fault::once_at("before_replace", &covers, move || land(&there, 9));
    let (rep, why) = match what {
      "undo" => (undo::undo_batch(&lib, &batch).unwrap(), "changed since, not undone"),
      "mix" => (one(&lib, cover(NewCover::Mix)), "changed since, not changed"),
      _ => (
        one(&lib, cover(NewCover::Picture(jpeg(2)))),
        "changed since, not changed",
      ),
    };
    assert_eq!(rep.skipped[0].reason, why, "{what}: {}", show(&rep));
    assert_eq!(shown(&lib), Some(jpeg(9)), "{what}");
    assert!(temps(&lib.root).is_empty(), "{what}");
    assert!(
      last_entry(&lib).note.unwrap().starts_with("not applied: changed since"),
      "{what}"
    );
    // Tried again, over what is there now.
    paint(&lib, 4);
    assert_eq!(shown(&lib), Some(jpeg(4)), "{what}");
  }
}

/// The other device's playlist of the same name lands while this one is being made: theirs stays, with its picture.
#[test]
fn a_playlist_that_could_not_be_made_leaves_the_name_its_picture() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, 1);
  let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
  let there = list_file(&lib);
  let theirs = there.clone();
  fault::once_at("before_rename", &there, move || {
    std::fs::write(theirs, "#EXTM3U\n").unwrap()
  });
  let rep = one(&lib, create());
  assert!(rep.applied.is_empty(), "{}", show(&rep));
  assert_eq!(rep.skipped[0].reason, "changed since, not changed");
  assert_eq!(shown(&lib), Some(jpeg(1)));
  // On balance nothing changed: there is nothing to undo.
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, gone);
  assert!(undo::undo_batch(&lib, &rep.batch).is_err());
}
