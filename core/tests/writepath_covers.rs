//! Playlist covers through the write path: a new file for every change, none ever changed or removed, undo as
//! one more file, what becomes of them when a playlist goes and comes back, two devices, bad input.

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::api::Core;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{journal, undo, BatchReport, Kind, NewCover, Op};
use soundhood_core::model::{DeviceId, Library, Platform};
use soundhood_core::playlist::covers::{key, CoverFile, MAX_BYTES};
use soundhood_core::{manifest, playlist};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::*;

const CHANGED_SINCE: &str = "changed since, not undone";

/// A one-colour JPEG: another shade, other bytes.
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

fn cover(name: &str, cover: NewCover) -> Op {
  Op::PlaylistCover {
    name: name.into(),
    cover,
  }
}

/// Sets a picture and returns the batch.
fn paint(lib: &Library, name: &str, shade: u8) -> String {
  let rep = one(lib, cover(name, NewCover::Picture(jpeg(shade))));
  assert_eq!(rep.applied.len(), 1, "{}", show(&rep));
  assert!(rep.failed.is_empty() && rep.skipped.is_empty(), "{}", show(&rep));
  rep.batch
}

fn undone(lib: &Library, batch: &str) {
  let u = undo::undo_batch(lib, batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
}

fn dir(root: &Path) -> PathBuf {
  root.join("_Playlists").join("_covers")
}

/// Every cover file with its bytes, in name order.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
  let Ok(rd) = std::fs::read_dir(dir(root)) else {
    return BTreeMap::new();
  };
  rd.flatten()
    .map(|e| {
      (
        e.file_name().to_string_lossy().to_string(),
        std::fs::read(e.path()).unwrap(),
      )
    })
    .filter(|(n, _)| n != ".nomedia")
    .collect()
}

/// The cover the playlist shows: the picture's bytes, `None` for the mix.
fn shown(root: &Path, name: &str) -> Option<Vec<u8>> {
  let mut all = playlist::list(root).unwrap();
  playlist::covers::fill(root, &mut all);
  let id = all.into_iter().find(|p| p.name == name).expect("the playlist").cover?;
  Some(playlist::covers::picture(root, &id).unwrap())
}

/// The newest file of a name, as its own name says.
fn newest(root: &Path, name: &str) -> CoverFile {
  files(root)
    .keys()
    .filter_map(|n| CoverFile::parse(n))
    .filter(|f| f.key == key(name))
    .max_by_key(|f| (f.time, f.id.clone()))
    .expect("a cover file")
}

/// Every file of `before` is still there, byte for byte.
fn only_grew(before: &BTreeMap<String, Vec<u8>>, root: &Path) {
  let now = files(root);
  for (name, bytes) in before {
    assert_eq!(now.get(name), Some(bytes), "{name}");
  }
}

fn clean_undos(lib: &Library) -> Vec<String> {
  let mut labels = Vec::new();
  while let Some(last) = undo::last_change(lib).unwrap() {
    let u = undo::undo_batch(lib, &last.batch).unwrap();
    assert!(
      u.failed.is_empty() && u.skipped.is_empty(),
      "{}: {}",
      last.label,
      show(&u)
    );
    labels.push(last.label);
  }
  labels
}

#[test]
fn set_again_and_the_mix_each_add_a_file_and_each_undo_adds_one_more() {
  let (_d, lib, _) = fixture_lib(10, false);
  let root = lib.root.as_path();
  let start = manifest::build(root).unwrap();
  let list = std::fs::read(root.join("_Playlists/Focus.m3u8")).unwrap();
  assert_eq!(shown(root, "Focus"), None);

  paint(&lib, "Focus", 1);
  let f = newest(root, "Focus");
  assert!(!f.mix && f.time > 1_700_000_000_000, "{}", f.name());
  assert_eq!(shown(root, "Focus"), Some(jpeg(1)));
  let e = entries(&lib).pop().unwrap();
  assert_eq!(
    (e.kind, e.committed, e.label.as_str()),
    (Kind::PlaylistCover, true, "Changed the cover of Focus")
  );
  assert_eq!((e.path_before.clone(), e.file_hash_before.clone()), (None, None));
  assert_eq!(
    e.path_after.as_ref().unwrap().as_str(),
    format!("_Playlists/_covers/{}", f.name())
  );
  assert_eq!(
    e.file_hash_after.as_deref(),
    Some(blake3::hash(&jpeg(1)).to_hex().as_str())
  );
  assert_eq!(e.playlists_touched[0].name, "Focus");

  let one_file = files(root);
  paint(&lib, "Focus", 2);
  assert_eq!(shown(root, "Focus"), Some(jpeg(2)));
  let rep = one(&lib, cover("Focus", NewCover::Mix));
  assert_eq!(rep.applied[0].label, "Set the cover of Focus to the default mix");
  assert_eq!(shown(root, "Focus"), None);
  let mix = newest(root, "Focus");
  assert!(mix.mix);
  assert_eq!(files(root)[&mix.name()], b"Focus\n", "one line, the playlist's name");
  assert_eq!(files(root).len(), 3);
  only_grew(&one_file, root);

  // Nothing to change: nothing written, nothing journaled.
  let lines = entries(&lib).len();
  for (op, why) in [
    (cover("Focus", NewCover::Mix), "already the default mix"),
    (cover("Late Night", NewCover::Mix), "already the default mix"),
  ] {
    let rep = one(&lib, op);
    assert!(rep.applied.is_empty());
    assert_eq!(rep.skipped[0].reason, why);
  }
  paint(&lib, "Late Night", 9);
  let rep = one(&lib, cover("Late Night", NewCover::Picture(jpeg(9))));
  assert_eq!(rep.skipped[0].reason, "already its cover");
  assert_eq!(entries(&lib).len(), lines + 1);

  let before = files(root);
  assert_eq!(
    clean_undos(&lib),
    [
      "Changed the cover of Late Night",
      "Set the cover of Focus to the default mix",
      "Changed the cover of Focus",
      "Changed the cover of Focus",
    ]
  );
  only_grew(&before, root);
  assert_eq!((shown(root, "Focus"), shown(root, "Late Night")), (None, None));
  assert_eq!(files(root).len(), before.len() + 4, "one file for each undo");
  assert_eq!(std::fs::read(root.join("_Playlists/Focus.m3u8")).unwrap(), list);
  assert!(temps(root).is_empty());
  // All the manifest sees is new cover files.
  let diff = manifest::diff(&start, &manifest::build(root).unwrap());
  assert_eq!(diff.len(), 8);
  assert!(
    diff.iter().all(|l| l.starts_with("added: _Playlists/_covers/")),
    "{diff:?}"
  );
  assert!(
    dir(root).join(".nomedia").exists(),
    "the phone's gallery does not show them"
  );
}

#[test]
fn an_undo_brings_the_very_bytes_back() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let b2 = paint(&lib, "Focus", 2);
  let b3 = one(&lib, cover("Focus", NewCover::Mix)).batch;
  undone(&lib, &b3);
  assert_eq!(shown(&lib.root, "Focus"), Some(jpeg(2)));
  undone(&lib, &b2);
  assert_eq!(shown(&lib.root, "Focus"), Some(jpeg(1)));
  let e = entries(&lib).pop().unwrap();
  assert_eq!(
    (e.source, e.label.as_str()),
    (format!("undo:{b2}"), "Restored the cover of Focus")
  );
  let again = undo::undo_batch(&lib, &b2).unwrap_err().reason();
  assert_eq!(again, "this change was undone already");
}

#[test]
fn an_undo_is_refused_when_the_cover_changed_again_or_the_earlier_one_is_gone() {
  let (_d, lib, _) = fixture_lib(6, false);
  let root = lib.root.as_path();
  let b1 = paint(&lib, "Focus", 1);
  let first = newest(root, "Focus");
  let b2 = paint(&lib, "Focus", 2);
  let before = files(root);
  let u = undo::undo_batch(&lib, &b1).unwrap();
  assert!(u.applied.is_empty() && u.failed.is_empty());
  assert_eq!(
    (u.skipped[0].path.as_str(), u.skipped[0].reason.as_str()),
    ("Focus", CHANGED_SINCE)
  );
  assert_eq!(files(root), before, "nothing written");

  // The earlier picture is gone, or another one lies under its name: nothing is guessed.
  let at = dir(root).join(first.name());
  for other in [Some(jpeg(7)), Some(b"no picture".to_vec()), None] {
    match &other {
      Some(bytes) => std::fs::write(&at, bytes).unwrap(),
      None => std::fs::remove_file(&at).unwrap(),
    }
    let u = undo::undo_batch(&lib, &b2).unwrap();
    assert_eq!(
      u.skipped[0].reason,
      "not undone: the earlier picture is not there any more"
    );
    assert_eq!(shown(root, "Focus"), Some(jpeg(2)));
  }
  std::fs::write(&at, jpeg(1)).unwrap();
  undone(&lib, &b2);
  undone(&lib, &b1);
  assert_eq!(shown(root, "Focus"), None);

  // The file the change left was swapped for another: not as the change left it.
  let b3 = paint(&lib, "Focus", 3);
  std::fs::write(dir(root).join(newest(root, "Focus").name()), jpeg(4)).unwrap();
  let u = undo::undo_batch(&lib, &b3).unwrap();
  assert_eq!(u.skipped[0].reason, CHANGED_SINCE);
}

#[test]
fn a_deleted_playlist_gets_its_cover_back_with_its_undo() {
  let (_d, lib, _) = fixture_lib(10, false);
  let root = lib.root.as_path();
  paint(&lib, "Focus", 1);
  let id = newest(root, "Focus");
  let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() });
  assert!(dir(root).join(id.name()).exists(), "the cover stays");
  undone(&lib, &gone.batch);
  assert_eq!(shown(root, "Focus"), Some(jpeg(1)));
  assert_eq!(newest(root, "Focus"), id, "by itself: no file was added");
}

/// Every way a playlist is made: its name had a picture, and the new one starts with the mix, in the same change.
#[test]
fn a_new_playlist_of_an_old_name_starts_with_the_mix() {
  for (how, name) in [("create", "Focus"), ("add", "Focus"), ("case", "FOCUS")] {
    let (_d, lib, fixture) = fixture_lib(10, false);
    let root = lib.root.as_path();
    paint(&lib, "Focus", 1);
    let gone = one(&lib, Op::PlaylistDelete { name: "Focus".into() }).batch;
    let before = files(root);
    let rep = match how {
      "add" => one(
        &lib,
        Op::PlaylistAdd {
          name: name.into(),
          rels: vec![rel(&fixture.tracks[0].rel)],
        },
      ),
      _ => one(&lib, Op::PlaylistCreate { name: name.into() }),
    };
    let label = match how {
      "add" => "Added 1 track to Focus".to_string(),
      _ => format!("Created playlist {name}"),
    };
    assert_eq!(rep.applied.len(), 1, "{how}: one row: {}", show(&rep));
    assert_eq!(rep.applied[0].label, label);
    assert_eq!(shown(root, name), None, "{how}");
    only_grew(&before, root);
    let last = undo::last_change(&lib).unwrap().unwrap();
    assert_eq!(
      (last.batch, last.label, last.count),
      (rep.batch.clone(), label, 1),
      "{how}"
    );

    // Undo takes the playlist away and gives the name its picture again, so the delete's undo finds it.
    undone(&lib, &rep.batch);
    assert!(!root.join(format!("_Playlists/{name}.m3u8")).exists());
    undone(&lib, &gone);
    assert_eq!(shown(root, "Focus"), Some(jpeg(1)), "{how}");
  }
}

#[test]
fn playlists_from_folders_start_with_the_mix_too() {
  let (_d, lib, fixture) = fixture_lib(20, false);
  let root = lib.root.as_path();
  let mut folders: Vec<&str> = fixture
    .tracks
    .iter()
    .filter_map(|t| t.rel.split_once('/'))
    .map(|(f, _)| f)
    .collect();
  folders.sort();
  folders.dedup();
  let made = one(&lib, Op::PlaylistsFromFolders);
  assert_eq!(made.applied.len(), folders.len(), "{}", show(&made));
  let (a, b) = (folders[0], folders[1]);
  paint(&lib, a, 1);
  paint(&lib, b, 2);
  for f in &folders {
    one(&lib, Op::PlaylistDelete { name: f.to_string() });
  }
  let again = one(&lib, Op::PlaylistsFromFolders);
  assert_eq!(again.applied.len(), folders.len(), "{}", show(&again));
  assert!(again.applied.iter().all(|x| x.label.starts_with("Created playlist ")));
  for f in &folders {
    assert_eq!(shown(root, f), None, "{f}");
  }
  let last = undo::last_change(&lib).unwrap().unwrap();
  assert_eq!(last.label, format!("Made {} playlists from folders", folders.len()));
  let u = undo::undo_batch(&lib, &again.batch).unwrap();
  assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
  assert_eq!(u.applied.len(), folders.len());
  assert_eq!(clean_undos(&lib).len(), folders.len() + 3);
  assert_eq!(playlist::list(root).unwrap().len(), 5, "as it began");
}

#[test]
fn a_new_playlist_without_an_old_picture_writes_no_cover() {
  let (_d, lib, _) = fixture_lib(6, false);
  one(&lib, Op::PlaylistCreate { name: "Fresh".into() });
  assert!(!dir(&lib.root).exists());
  paint(&lib, "Fresh", 1);
  one(&lib, cover("Fresh", NewCover::Mix));
  one(&lib, Op::PlaylistDelete { name: "Fresh".into() });
  let before = files(&lib.root);
  one(&lib, Op::PlaylistCreate { name: "Fresh".into() });
  assert_eq!(files(&lib.root), before);
}

/// The new playlist got a cover of its own before its creation was undone: the playlist goes, that cover stands.
#[test]
fn undoing_a_creation_leaves_a_newer_cover_alone() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  one(&lib, Op::PlaylistDelete { name: "Focus".into() });
  let made = one(&lib, Op::PlaylistCreate { name: "Focus".into() }).batch;
  paint(&lib, "Focus", 2);
  let before = files(&lib.root);
  undone(&lib, &made);
  assert_eq!(files(&lib.root), before);
}

#[test]
fn a_changed_new_playlist_keeps_its_mix_when_its_undo_is_refused() {
  let (_d, lib, fixture) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  one(&lib, Op::PlaylistDelete { name: "Focus".into() });
  let made = one(&lib, Op::PlaylistCreate { name: "Focus".into() }).batch;
  one(
    &lib,
    Op::PlaylistAdd {
      name: "Focus".into(),
      rels: vec![rel(&fixture.tracks[0].rel)],
    },
  );
  let before = files(&lib.root);
  let u = undo::undo_batch(&lib, &made).unwrap();
  assert_eq!(u.skipped[0].reason, CHANGED_SINCE);
  assert_eq!(files(&lib.root), before, "the two are never split up");
  assert_eq!(shown(&lib.root, "Focus"), None);
}

#[test]
fn names_in_another_case_or_unicode_form_are_one_playlist() {
  let (_d, lib, _) = fixture_lib(6, false);
  let root = lib.root.as_path();
  let nfd = "Cafe\u{301} Mix";
  std::fs::write(root.join(format!("_Playlists/{nfd}.m3u8")), "#EXTM3U\n").unwrap();
  for (typed, shade) in [("caf\u{e9} mix", 1), ("CAF\u{c9} MIX", 2), (nfd, 3)] {
    let rep = one(&lib, cover(typed, NewCover::Picture(jpeg(shade))));
    assert_eq!(
      rep.applied[0].label,
      format!("Changed the cover of {nfd}"),
      "spelled as on disk"
    );
    assert_eq!(shown(root, nfd), Some(jpeg(shade)));
  }
  let keys: std::collections::BTreeSet<String> = files(root).keys().map(|n| n[..16].to_string()).collect();
  assert_eq!(keys.len(), 1);
}

/// A playlist the app does not write may have a cover: the playlist itself is not touched.
#[test]
fn another_programs_playlist_and_an_old_m3u_can_have_a_cover() {
  let (_d, lib, _) = fixture_lib(6, false);
  let root = lib.root.as_path();
  let foreign = "\u{feff}#EXTM3U\r\n#EXTINF:3,x\r\na.mp3\r\n";
  std::fs::write(root.join("_Playlists/Theirs.m3u8"), foreign).unwrap();
  std::fs::write(root.join("_Playlists/Old.m3u"), "a.mp3\n").unwrap();
  for name in ["Theirs", "Old"] {
    let b = paint(&lib, name, 1);
    assert_eq!(shown(root, name), Some(jpeg(1)));
    undone(&lib, &b);
    assert_eq!(shown(root, name), None);
  }
  assert_eq!(
    std::fs::read(root.join("_Playlists/Theirs.m3u8")).unwrap(),
    foreign.as_bytes()
  );
  assert_eq!(std::fs::read(root.join("_Playlists/Old.m3u")).unwrap(), b"a.mp3\n");
}

#[test]
fn bad_input_is_refused_before_anything_is_written() {
  let (_d, lib, _) = fixture_lib(6, false);
  let mut big = jpeg(1);
  big.resize(MAX_BYTES + 1, 0);
  let mut small = std::io::Cursor::new(Vec::new());
  image::RgbImage::new(63, 63)
    .write_to(&mut small, image::ImageFormat::Jpeg)
    .unwrap();
  let mut png = std::io::Cursor::new(Vec::new());
  image::RgbImage::new(96, 96)
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
  let cases = [
    ("Focus", Vec::new(), "the picture is not a JPEG the app can read"),
    ("Focus", png.into_inner(), "the picture is not a JPEG the app can read"),
    (
      "Focus",
      jpeg(1)[..20].to_vec(),
      "the picture is not a JPEG the app can read",
    ),
    ("Focus", big, "the picture is larger than 2 MB"),
    (
      "Focus",
      small.into_inner(),
      "the picture is smaller than 64 x 64 pixels",
    ),
    ("Nope", jpeg(1), "No playlist named Nope"),
    ("../Focus", jpeg(1), "No playlist named ../Focus"),
    ("", jpeg(1), "No playlist named "),
  ];
  for (name, bytes, why) in cases {
    let rep = one(&lib, cover(name, NewCover::Picture(bytes)));
    assert!(rep.applied.is_empty() && rep.skipped.is_empty(), "{}", show(&rep));
    assert_eq!(rep.failed[0].error, why);
  }
  assert!(!dir(&lib.root).exists());
  assert!(entries(&lib).is_empty(), "nothing journaled");
}

/// A device whose clock is behind writes one more than the newest time there is, so its choice is the newest.
#[test]
fn a_clock_that_is_behind_still_makes_the_newest_file() {
  let (_d, lib, _) = fixture_lib(6, false);
  let root = lib.root.as_path();
  std::fs::create_dir_all(dir(root)).unwrap();
  let ahead = CoverFile {
    key: key("Focus"),
    time: 4_000_000_000_000,
    id: "ffffffff".into(),
    mix: false,
  };
  std::fs::write(dir(root).join(ahead.name()), jpeg(9)).unwrap();
  let b = paint(&lib, "Focus", 1);
  assert_eq!(newest(root, "Focus").time, ahead.time + 1);
  assert_eq!(shown(root, "Focus"), Some(jpeg(1)));
  undone(&lib, &b);
  assert_eq!(newest(root, "Focus").time, ahead.time + 2);
  assert_eq!(shown(root, "Focus"), Some(jpeg(9)));

  // No later time can be written: refused, nothing changed.
  let last = CoverFile {
    time: 999_999_999_999_999,
    ..ahead
  };
  std::fs::write(dir(root).join(last.name()), jpeg(9)).unwrap();
  let before = files(root);
  let rep = one(&lib, cover("Focus", NewCover::Picture(jpeg(2))));
  assert_eq!(rep.failed[0].error, "the date of its newest cover is too far ahead");
  assert_eq!(files(root), before);
}

/// The phone's sync as it copies covers and journals: what is missing or of another size, down first, then up.
fn sync(phone: &Library, remote: &Path) {
  let copy = |from: &Path, to: &Path, folder: &str| {
    let Ok(rd) = std::fs::read_dir(from.join(folder)) else {
      return;
    };
    std::fs::create_dir_all(to.join(folder)).unwrap();
    for e in rd
      .flatten()
      .filter(|e| e.file_name() != ".nomedia" && e.path().is_file())
    {
      let dest = to.join(folder).join(e.file_name());
      let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
      if size(&dest) != size(&e.path()) {
        std::fs::copy(e.path(), &dest).unwrap();
      }
    }
  };
  let journal = |d: &str| format!("_Soundhood/journal/{d}");
  for (folder, way) in [
    ("_Playlists/_covers".to_string(), "both"),
    (journal("pc"), "down"),
    (journal("phone"), "up"),
  ] {
    if way != "up" {
      copy(remote, &phone.root, &folder);
    }
    if way != "down" {
      copy(&phone.root, remote, &folder);
    }
  }
}

#[test]
fn two_devices_end_with_the_newest_choice_and_no_sync_takes_it_back() {
  let (_a, mut pc, _) = fixture_lib(6, false);
  let (_b, mut phone, _) = fixture_lib(6, false);
  (pc.device, pc.platform) = (DeviceId("pc".into()), Platform::Desktop);
  phone.device = DeviceId("phone".into());
  // The PC's folder is what Proton Drive holds.
  let remote = pc.root.clone();
  let both = |want: Option<u8>, what: &str| {
    for l in [&pc, &phone] {
      assert_eq!(shown(&l.root, "Focus"), want.map(jpeg), "{what}: {}", l.device);
    }
  };
  paint(&pc, "Focus", 1);
  sync(&phone, &remote);
  both(Some(1), "the PC's cover reaches the phone");
  assert!(!dir(&pc.root).join(".nomedia").exists(), "no marker on a PC");

  // The phone chooses another one; the older one on Proton cannot come back over it.
  let on_phone = paint(&phone, "Focus", 2);
  sync(&phone, &remote);
  both(Some(2), "the phone's");
  sync(&phone, &remote);
  both(Some(2), "again");

  // Both change it before they meet: the later one is the cover on both.
  let on_pc = paint(&pc, "Focus", 3);
  std::thread::sleep(std::time::Duration::from_millis(5));
  let later = paint(&phone, "Focus", 4);
  sync(&phone, &remote);
  both(Some(4), "the later one");
  let u = undo::undo_batch(&pc, &on_pc).unwrap();
  assert_eq!(u.skipped[0].reason, CHANGED_SINCE, "the PC's own is not what it shows");

  // The PC undoes the phone's change (the journal travelled): the phone made it over its own earlier one, so that is
  // the cover again, and no sync undoes the undo.
  undone(&pc, &later);
  for what in ["undone on the PC", "and again"] {
    sync(&phone, &remote);
    both(Some(2), what);
  }
  assert_eq!(files(&pc.root), files(&phone.root));
  // What the PC undid counts as undone on the phone, and the phone goes on from there.
  let twice = undo::undo_batch(&phone, &later).unwrap_err().reason();
  assert_eq!(twice, "this change was undone already");
  undone(&phone, &on_phone);
  sync(&phone, &remote);
  both(Some(1), "the phone's first change undone too");
}

#[test]
fn two_files_of_one_time_are_told_apart_by_their_id() {
  let (_d, lib, _) = fixture_lib(6, false);
  std::fs::create_dir_all(dir(&lib.root)).unwrap();
  for (id, shade) in [("00000001", 1), ("00000002", 2)] {
    let f = CoverFile {
      key: key("Focus"),
      time: 1_800_000_000_000,
      id: id.into(),
      mix: false,
    };
    std::fs::write(dir(&lib.root).join(f.name()), jpeg(shade)).unwrap();
  }
  assert_eq!(shown(&lib.root, "Focus"), Some(jpeg(2)));
}

/// What else lies in the folder is nobody's cover and is left alone.
#[test]
fn other_files_in_the_folder_are_left_alone() {
  let (_d, lib, _) = fixture_lib(6, false);
  std::fs::create_dir_all(dir(&lib.root)).unwrap();
  let twin = format!("{}.001790000000000-00000000 (1).jpg", key("Focus"));
  for name in ["holiday.jpg", &twin, "x.mix"] {
    std::fs::write(dir(&lib.root).join(name), b"theirs").unwrap();
  }
  let b = paint(&lib, "Focus", 1);
  undone(&lib, &b);
  for name in ["holiday.jpg", &twin, "x.mix"] {
    assert_eq!(files(&lib.root)[name], b"theirs", "{name}");
  }
  assert_eq!(shown(&lib.root, "Focus"), None);
}

/// A version that does not know a kind of change skips its lines and reads the rest; this one does the same with
/// kinds to come.
#[test]
fn a_journal_line_of_an_unknown_kind_is_skipped() {
  let (_d, lib, _) = fixture_lib(6, false);
  paint(&lib, "Focus", 1);
  let folder = lib.root.join("_Soundhood/journal").join(&lib.device.0);
  let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
  let text = std::fs::read_to_string(&file).unwrap();
  assert!(text.contains("\"kind\":\"playlist_cover\""), "{text}");
  let before = entries(&lib);
  let unknown = text
    .replace("\"playlist_cover\"", "\"from_a_later_version\"")
    .replace("\"id\":\"", "\"id\":\"f");
  std::fs::write(&file, format!("{text}{unknown}")).unwrap();
  assert_eq!(entries(&lib), before);
  assert_eq!(journal::read_all(&lib.root).unwrap(), before);
  assert_eq!(clean_undos(&lib), ["Changed the cover of Focus"]);
}

/// The host's way in: the list names the cover, a set and its undo change it, the index is not walked for it.
#[test]
fn the_api_sets_lists_and_undoes_a_cover() {
  let (_d, lib, _) = fixture_lib(6, false);
  let data = tempfile::tempdir().unwrap();
  let (core, _) = Core::open(&lib.root, data.path(), None).unwrap();
  let of = |name: &str| {
    core
      .playlists()
      .unwrap()
      .into_iter()
      .find(|p| p.name == name)
      .unwrap()
      .cover
  };
  assert_eq!(of("Focus"), None);
  let (pl, report) = core.playlist_cover_set("focus", NewCover::Picture(jpeg(1))).unwrap();
  assert_eq!((pl.name.as_str(), report.applied.len()), ("Focus", 1));
  assert_eq!(pl.cover, of("Focus"));
  let id = pl.cover.unwrap();
  assert_eq!(playlist::covers::picture(&lib.root, &id).unwrap(), jpeg(1));
  // Every answer that is a playlist names it.
  let (same, _) = core.playlist_create("Focus").unwrap();
  assert_eq!(same.cover, Some(id.clone()));
  let (all, _) = core.playlists_from_folders().unwrap();
  assert_eq!(all.iter().find(|p| p.name == "Focus").unwrap().cover, Some(id));
  let made = core.last_change().unwrap().unwrap();
  core.undo_batch(&made.batch).unwrap();
  core.undo_last().unwrap();
  assert_eq!(of("Focus"), None);
  // A refusal is the call's error, in plain words.
  for (name, bytes, why) in [
    ("Focus", b"no".to_vec(), "the picture is not a JPEG the app can read"),
    ("Nope", jpeg(1), "No playlist named Nope"),
  ] {
    let err = core.playlist_cover_set(name, NewCover::Picture(bytes)).unwrap_err();
    assert_eq!(err.reason(), why);
  }
  let (pl, report) = core.playlist_cover_set("Focus", NewCover::Mix).unwrap();
  assert!(pl.cover.is_none() && report.applied.is_empty());
}
