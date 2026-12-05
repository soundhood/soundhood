//! Playlist covers: what an undo may reach and what it brings back when a cover was changed and set back, when a
//! playlist was made, deleted and made again, when a cover file cannot be read; and what trouble with the folder of
//! covers must never stop. The plain cases are in `writepath_covers.rs`, the crashes in `kill_covers.rs`.

#[path = "writepath_support.rs"]
mod support;

#[cfg(windows)]
use soundhood_core::api::Core;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{undo, BatchReport, NewCover, Op};
use soundhood_core::model::{DeviceId, Library};
use soundhood_core::playlist;
use soundhood_core::playlist::covers::{key, CoverFile};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::*;

const CHANGED_SINCE: &str = "changed since, not undone";
const UNDONE_ALREADY: &str = "this change was undone already";
const TOO_FAR: &str = "the date of its newest cover is too far ahead";

/// 64 x 64, `n` in a comment: every n is another picture.
fn pic(n: u8) -> Vec<u8> {
  let mut out = vec![0xff, 0xd8, 0xff, 0xfe, 0x00, 0x03, n];
  out.extend([0xff, 0xc0, 0x00, 0x0b, 8, 0, 64, 0, 64, 1, 1, 0x11, 0, 0xff, 0xd9]);
  out
}

fn one(lib: &Library, op: Op) -> BatchReport {
  apply(lib, vec![op], &ApplyOptions::default())
}

fn set(lib: &Library, name: &str, cover: NewCover) -> BatchReport {
  let name = name.into();
  one(lib, Op::PlaylistCover { name, cover })
}

/// A change that went through whole; its batch.
fn batch_of(rep: BatchReport) -> String {
  assert!(
    rep.applied.len() == 1 && rep.failed.is_empty() && rep.skipped.is_empty(),
    "{}",
    show(&rep)
  );
  rep.batch
}

fn paint(lib: &Library, name: &str, n: u8) -> String {
  batch_of(set(lib, name, NewCover::Picture(pic(n))))
}

fn mix(lib: &Library, name: &str) -> String {
  batch_of(set(lib, name, NewCover::Mix))
}

fn create(lib: &Library, name: &str) -> BatchReport {
  one(lib, Op::PlaylistCreate { name: name.into() })
}

fn make(lib: &Library, name: &str) -> String {
  batch_of(create(lib, name))
}

fn remove(lib: &Library, name: &str) -> String {
  batch_of(one(lib, Op::PlaylistDelete { name: name.into() }))
}

fn undone(lib: &Library, batch: &str) {
  let u = undo::undo_batch(lib, batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
}

/// The undo of `batch` is refused because of what came after it, and writes nothing.
fn refused(lib: &Library, batch: &str) {
  let before = files(&lib.root);
  let u = undo::undo_batch(lib, batch).unwrap();
  assert!(u.applied.is_empty() && u.failed.is_empty(), "{}", show(&u));
  assert_eq!(u.skipped[0].reason, CHANGED_SINCE);
  assert_eq!(files(&lib.root), before, "nothing written");
}

fn dir(root: &Path) -> PathBuf {
  root.join("_Playlists").join("_covers")
}

/// Every cover file with its bytes (none for a folder of such a name).
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
  let rd = std::fs::read_dir(dir(root)).into_iter().flatten().flatten();
  rd.map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
    .filter(|(n, _)| CoverFile::parse(n).is_some())
    .map(|(n, p)| (n, std::fs::read(p).unwrap_or_default()))
    .collect()
}

/// Every playlist with its songs and the picture it shows (`None`: the mix).
fn state(root: &Path) -> BTreeMap<String, (Vec<String>, Option<u8>)> {
  let mut all = playlist::list(root).unwrap();
  playlist::covers::fill(root, &mut all);
  all
    .into_iter()
    .map(|p| {
      let shown = p.cover.and_then(|id| playlist::covers::picture(root, &id).ok());
      (p.name, (p.entries, shown.map(|b| b[6])))
    })
    .collect()
}

fn shown(lib: &Library, name: &str) -> Option<u8> {
  state(&lib.root).remove(name).expect("the playlist").1
}

fn newest(root: &Path, name: &str) -> CoverFile {
  files(root)
    .keys()
    .filter_map(|n| CoverFile::parse(n))
    .filter(|f| f.key == key(name))
    .max_by_key(|f| (f.time, f.id.clone()))
    .expect("a cover file")
}

/// The same picture chosen again, or the mix, is a choice of its own: an older change is not undone under it. Newest
/// first, every one is.
#[test]
fn an_undo_is_refused_when_the_cover_was_changed_and_set_back() {
  let (_d, lib, _) = fixture_lib(6, false);
  let b1 = paint(&lib, "Focus", 1);
  let b2 = paint(&lib, "Focus", 2);
  let b3 = paint(&lib, "Focus", 1);
  refused(&lib, &b1);
  let m1 = mix(&lib, "Focus");
  let b4 = paint(&lib, "Focus", 2);
  let m2 = mix(&lib, "Focus");
  refused(&lib, &m1);
  // A change that was undone is none any more, however often that went on.
  undone(&lib, &m2);
  let b5 = paint(&lib, "Focus", 5);
  undone(&lib, &b5);
  undone(&lib, &b4);
  refused(&lib, &b3);
  for b in [&m1, &b3, &b2, &b1] {
    undone(&lib, b);
  }
  assert_eq!(shown(&lib, "Focus"), None);
}

/// A playlist of that name made since is another one: no change of the old one is undone on it.
#[test]
fn an_undo_never_reaches_a_new_playlist_of_the_name() {
  for with_mix in [false, true] {
    let (_d, lib, fixture) = fixture_lib(6, false);
    let b1 = paint(&lib, "Focus", 1);
    let last = if with_mix { mix(&lib, "Focus") } else { b1 };
    let gone = remove(&lib, "Focus");
    let made = if with_mix {
      make(&lib, "Focus")
    } else {
      let rels = vec![rel(&fixture.tracks[0].rel)];
      let name = "focus".into();
      batch_of(one(&lib, Op::PlaylistAdd { name, rels }))
    };
    refused(&lib, &last);
    // The new one is taken back: the old changes can be undone again.
    undone(&lib, &made);
    undone(&lib, &gone);
    undone(&lib, &last);
    assert_eq!(shown(&lib, "Focus"), with_mix.then_some(1));
  }
}

/// Whatever was done with the name in between, the playlist comes back with the cover it had.
#[test]
fn undoing_a_delete_brings_its_cover_back_whatever_came_between() {
  for old in [Some(1), None] {
    for new in [None, Some(2)] {
      let (_d, lib, _) = fixture_lib(6, false);
      if let Some(n) = old {
        paint(&lib, "Focus", n);
      }
      let gone = remove(&lib, "Focus");
      make(&lib, "FOCUS");
      if let Some(n) = new {
        paint(&lib, "Focus", n);
      }
      remove(&lib, "Focus");
      let before = files(&lib.root);
      undone(&lib, &gone);
      assert_eq!(shown(&lib, "Focus"), old, "{old:?} {new:?}");
      let now = files(&lib.root);
      assert!(before.iter().all(|(n, b)| now.get(n) == Some(b)), "{old:?} {new:?}");
      assert_eq!(undo::undo_batch(&lib, &gone).unwrap_err().reason(), UNDONE_ALREADY);
    }
  }
}

/// The other device gave the playlist a cover while this one deleted it: that is no playlist in between.
#[test]
fn undoing_a_delete_leaves_a_cover_that_arrived_meanwhile() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let gone = remove(&lib, "Focus");
  let last = newest(&lib.root, "Focus");
  let theirs = CoverFile {
    time: last.time + 1,
    id: "0000beef".into(),
    ..last
  };
  std::fs::write(dir(&lib.root).join(theirs.name()), pic(9)).unwrap();
  undone(&lib, &gone);
  assert_eq!(shown(&lib, "Focus"), Some(9));
}

/// A delete that an earlier version put on record: undone as before, the cover as it is.
#[test]
fn a_delete_without_a_note_of_its_cover_is_undone_as_before() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let gone = remove(&lib, "Focus");
  let folder = lib.root.join("_Soundhood/journal").join(&lib.device.0);
  let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
  let text = std::fs::read_to_string(&file).unwrap();
  let noted = format!(",\"cover\":\"{}\"", newest(&lib.root, "Focus").name());
  assert!(text.contains(&noted), "{text}");
  std::fs::write(&file, text.replace(&noted, "")).unwrap();
  undone(&lib, &gone);
  assert_eq!(shown(&lib, "Focus"), Some(1));
}

/// Makes the newest cover file of Focus one that cannot be read.
fn spoil(lib: &Library, how: &str) {
  let at = dir(&lib.root).join(newest(&lib.root, "Focus").name());
  match how {
    "empty" => std::fs::write(&at, b"").unwrap(),
    "cut off" => std::fs::write(&at, &pic(1)[..pic(1).len() - 2]).unwrap(),
    _ => {
      std::fs::remove_file(&at).unwrap();
      std::fs::create_dir(&at).unwrap();
    }
  }
}

/// What cannot be read shows the mix, so that is what an undo brings back, and nothing stays stuck on it.
#[test]
fn an_undo_over_a_picture_that_could_not_be_read_gives_the_mix() {
  for how in ["empty", "cut off", "a folder"] {
    let (_d, lib, _) = fixture_lib(6, false);
    paint(&lib, "Focus", 1);
    spoil(&lib, how);
    assert_eq!(shown(&lib, "Focus"), None, "{how}");
    let b2 = paint(&lib, "Focus", 2);
    undone(&lib, &b2);
    assert_eq!(shown(&lib, "Focus"), None, "{how}");

    // A new playlist over one, and that taken back; then the old one comes back.
    let (_d, lib, _) = fixture_lib(6, false);
    paint(&lib, "Focus", 1);
    spoil(&lib, how);
    let gone = remove(&lib, "Focus");
    let made = make(&lib, "Focus");
    undone(&lib, &made);
    undone(&lib, &gone);
    assert_eq!(shown(&lib, "Focus"), None, "{how}");
  }
}

/// A folder of covers that cannot be listed stops no playlist: one is made, filled, deleted and brought back.
#[test]
fn trouble_with_the_folder_of_covers_stops_no_playlist() {
  let (_d, lib, fixture) = fixture_lib(12, false);
  std::fs::write(dir(&lib.root), b"a file in its place").unwrap();
  let rels = vec![rel(&fixture.tracks[0].rel)];
  let new = make(&lib, "Brand new");
  let name = "Other new".into();
  batch_of(one(&lib, Op::PlaylistAdd { name, rels }));
  let made = one(&lib, Op::PlaylistsFromFolders);
  assert!(made.applied.len() > 1 && made.failed.is_empty(), "{}", show(&made));
  let gone = remove(&lib, "Other new");
  undone(&lib, &gone);
  undone(&lib, &new);
  // What is about a cover says what is wrong, without the system's number.
  let rep = set(&lib, "Focus", NewCover::Picture(pic(1)));
  assert!(
    rep.applied.is_empty() && !rep.failed[0].error.contains("os error"),
    "{}",
    show(&rep)
  );
}

/// The old picture cannot be replaced by the mix: the playlist is made, and the report says what it shows.
#[test]
fn a_new_playlist_is_made_when_its_old_cover_cannot_be_replaced() {
  let (_d, lib, fixture) = fixture_lib(12, false);
  std::fs::create_dir_all(dir(&lib.root)).unwrap();
  let last = CoverFile {
    key: key("Focus"),
    time: 999_999_999_999_999,
    id: "0000beef".into(),
    mix: false,
  };
  std::fs::write(dir(&lib.root).join(last.name()), pic(9)).unwrap();
  let gone = remove(&lib, "Focus");
  let rels = vec![rel(&fixture.tracks[0].rel)];
  let name = "Focus".to_string();
  for op in [
    Op::PlaylistCreate { name: name.clone() },
    Op::PlaylistAdd { name, rels },
  ] {
    let rep = one(&lib, op);
    assert_eq!((rep.applied.len(), rep.skipped.len()), (1, 0), "{}", show(&rep));
    assert_eq!(
      (rep.failed[0].path.as_str(), rep.failed[0].error.clone()),
      ("Focus", format!("its old cover is still there: {TOO_FAR}"))
    );
    undone(&lib, &rep.batch);
  }
  undone(&lib, &gone);

  // The same for a playlist of a folder: it is in the list of those made.
  let folder = fixture.tracks.iter().find_map(|t| t.rel.split_once('/')).unwrap().0;
  let last = CoverFile {
    key: key(folder),
    ..last
  };
  std::fs::write(dir(&lib.root).join(last.name()), pic(9)).unwrap();
  let rep = one(&lib, Op::PlaylistsFromFolders);
  let label = format!("Created playlist {folder}");
  assert!(rep.applied.iter().any(|a| a.label == label), "{}", show(&rep));
  assert_eq!(rep.failed.len(), 1, "{}", show(&rep));
}

/// "Undo last change", over and over: every step back is exactly what was there before that change.
#[test]
fn undoing_in_order_is_exact_whatever_was_done() {
  for seed in 1..=6u64 {
    let (_d, lib, fixture) = fixture_lib(8, false);
    let root = lib.root.as_path();
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = move |n: usize| {
      x ^= x << 13;
      x ^= x >> 7;
      x ^= x << 17;
      usize::try_from(x % n as u64).unwrap()
    };
    let names = ["Focus", "FOCUS", "Ambient", "Cafe\u{301}", "caf\u{e9}"];
    let mut before = Vec::new();
    for n in 0..18u8 {
      let was = (state(root), files(root));
      let name = names[rnd(names.len())];
      let rep = match rnd(9) {
        0..=2 => set(&lib, name, NewCover::Picture(pic(n + 1))),
        3 => set(&lib, name, NewCover::Mix),
        4 => create(&lib, name),
        5 => one(&lib, Op::PlaylistDelete { name: name.into() }),
        6 => {
          let rels = vec![rel(&fixture.tracks[rnd(8)].rel)];
          one(
            &lib,
            Op::PlaylistAdd {
              name: name.into(),
              rels,
            },
          )
        }
        7 => match undo::last_change(&lib).unwrap() {
          Some(last) => {
            undo::undo_batch(&lib, &last.batch).unwrap();
            before.pop();
            continue;
          }
          None => continue,
        },
        _ => one(&lib, Op::PlaylistsFromFolders),
      };
      let now = files(root);
      assert!(was.1.iter().all(|(f, b)| now.get(f) == Some(b)), "a file was changed");
      if !rep.applied.is_empty() {
        before.push((was.0, rep.batch));
      }
    }
    while let Some(last) = undo::last_change(&lib).unwrap() {
      let (want, batch) = before.pop().expect("a change nobody made");
      assert_eq!(last.batch, batch, "seed {seed}: {}", last.label);
      let u = undo::undo_batch(&lib, &batch).unwrap();
      assert!(u.failed.is_empty() && u.skipped.is_empty(), "seed {seed}: {}", show(&u));
      assert_eq!(state(root), want, "seed {seed}: {}", last.label);
    }
    assert!(before.is_empty(), "seed {seed}: a change that could not be undone");
  }
}

/// The undo of a creation on another device: what this one did not get to do, that one can.
#[test]
fn an_undo_can_be_run_again_for_what_it_did_not_put_back() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let gone = remove(&lib, "Focus");
  let made = make(&lib, "Focus");
  // The cover cannot be written just then.
  let aside = dir(&lib.root).with_file_name("aside");
  std::fs::rename(dir(&lib.root), &aside).unwrap();
  std::fs::write(dir(&lib.root), b"in its place").unwrap();
  let u = undo::undo_batch(&lib, &made).unwrap();
  assert_eq!((u.applied.len(), u.failed.len()), (1, 1), "{}", show(&u));
  assert!(u.failed[0].error.starts_with("cover not put back: "), "{}", show(&u));
  std::fs::remove_file(dir(&lib.root)).unwrap();
  std::fs::rename(&aside, dir(&lib.root)).unwrap();

  let mut other = lib.clone();
  other.device = DeviceId("other-device".into());
  let u = undo::undo_batch(&other, &made).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert_eq!(u.applied[0].label, "Restored the cover of Focus");
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
  assert_eq!(undo::undo_batch(&lib, &made).unwrap_err().reason(), UNDONE_ALREADY);
  let files_now = files(&lib.root);
  undone(&lib, &gone);
  assert_eq!(shown(&lib, "Focus"), Some(1));
  assert_eq!(files(&lib.root), files_now, "by itself");
}

/// Run again later, an undo that was whole changes nothing of what came after it.
#[test]
fn a_whole_undo_is_never_run_again() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let gone = remove(&lib, "Focus");
  let made = make(&lib, "Focus");
  let own = paint(&lib, "Focus", 2);
  undone(&lib, &made); // its own cover stands
  for batch in [&made, &gone] {
    if *batch == gone {
      undone(&lib, &gone);
    }
    let before = files(&lib.root);
    assert_eq!(undo::undo_batch(&lib, batch).unwrap_err().reason(), UNDONE_ALREADY);
    assert_eq!(files(&lib.root), before);
  }
  assert_eq!(shown(&lib, "Focus"), Some(1), "the deleted playlist's own cover");
  paint(&lib, "Focus", 3);
  for batch in [&made, &gone] {
    assert_eq!(undo::undo_batch(&lib, batch).unwrap_err().reason(), UNDONE_ALREADY);
  }
  refused(&lib, &own);
  assert_eq!(shown(&lib, "Focus"), Some(3));
}

/// Another playlist is held by another program: the cover is saved, and the answer says so.
#[cfg(windows)]
#[test]
fn a_cover_is_saved_and_answered_while_another_playlist_is_held() {
  use std::os::windows::fs::OpenOptionsExt;
  let hold = |at: PathBuf| {
    let mut how = std::fs::OpenOptions::new();
    how.read(true).share_mode(0).open(at).unwrap()
  };
  let (_d, lib, _) = fixture_lib(6, false);
  let data = tempfile::tempdir().unwrap();
  let (core, _) = Core::open(&lib.root, data.path(), None).unwrap();
  let held = hold(lib.root.join("_Playlists/Late Night.m3u8"));
  let (pl, rep) = core
    .playlist_cover_set("focus", NewCover::Picture(pic(1)))
    .expect("saved and answered");
  assert_eq!((pl.name.as_str(), rep.applied.len()), ("Focus", 1));
  assert!(pl.cover.is_some() && !pl.entries.is_empty());
  let (pl, _) = core.playlist_cover_set("Focus", NewCover::Mix).expect("the mix too");
  assert_eq!(pl.cover, None);
  drop(held);
  // Its own list cannot be read: refused before anything is written.
  let held = hold(lib.root.join("_Playlists/Focus.m3u8"));
  let before = files(&lib.root);
  assert!(core.playlist_cover_set("Focus", NewCover::Picture(pic(2))).is_err());
  assert_eq!(files(&lib.root), before);
  drop(held);
  assert_eq!(shown(&lib, "Focus"), None);
}
