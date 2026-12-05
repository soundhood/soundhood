//! When songs were added and the year they came out: taken from the files, never newer after an edit,
//! a move, a delete or a rebuild, and read in the background for the rows the legacy cache seeded.

#[path = "writepath_support.rs"]
mod support;

use rusqlite::Connection;
use soundhood_core::api::Core;
use soundhood_core::fixtures::FixtureReport;
use soundhood_core::index::{FillCursor, FillStep};
use soundhood_core::model::{Platform, RelPath};
use soundhood_core::{fs, Track};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use support::*;

const DAY: i64 = 86_400;

/// Opens the library with its app data in `app`. Deletes go to the app bin inside the temp library,
/// never to this machine's recycle bin.
fn open(root: &Path, app: &Path, legacy: Option<&Path>) -> Core {
  let (mut core, _) = Core::open(root, app, legacy).unwrap();
  core.lib.platform = Platform::Android;
  core
}

fn sql(core: &Core) -> Connection {
  Connection::open(core.index_path()).unwrap()
}

fn now() -> i64 {
  SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

fn set_mtime(abs: &Path, at: i64) {
  let f = std::fs::OpenOptions::new().write(true).open(abs).unwrap();
  f.set_modified(UNIX_EPOCH + Duration::from_secs(at as u64)).unwrap();
}

fn by_rel(core: &Core, tracks: &[Track]) -> HashMap<String, Track> {
  tracks
    .iter()
    .map(|t| (core.rel(Path::new(&t.path)).unwrap().to_string(), t.clone()))
    .collect()
}

fn one(core: &Core, rel: &RelPath) -> Track {
  by_rel(core, &core.scan().unwrap())
    .remove(rel.as_str())
    .unwrap_or_else(|| panic!("{rel} is listed"))
}

/// FNV-1a 64, as the pre-rebuild host named its cache file.
fn fnv64(s: &str) -> u64 {
  s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
    (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
  })
}

/// Writes the pre-rebuild JSON tag cache for these files into `cache`: what it knew, title, artist,
/// length and stamp.
fn write_legacy_cache(root: &Path, cache: &Path, tracks: &[Track]) {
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
  let name = format!("library-{:016x}.json", fnv64(&root.to_string_lossy()));
  std::fs::write(cache.join(name), serde_json::to_string(&legacy).unwrap()).unwrap();
}

/// A fixture library whose index was seeded from the legacy cache (nothing read), as an upgrade of
/// the owner's first version left it.
struct Seeded {
  root: tempfile::TempDir,
  app: tempfile::TempDir,
  report: FixtureReport,
  /// The list a full read gives.
  want: Vec<Track>,
}

fn seeded(tracks: usize) -> (Seeded, Core) {
  let (root, _, report) = fixture_lib(tracks, true);
  let full = tempfile::tempdir().unwrap();
  let want = open(root.path(), full.path(), None).scan().unwrap();
  let app = tempfile::tempdir().unwrap();
  let cache = app.path().join("cache");
  write_legacy_cache(root.path(), &cache, &want);
  let core = open(root.path(), app.path(), Some(&cache));
  (
    Seeded {
      root,
      app,
      report,
      want,
    },
    core,
  )
}

/// Runs steps of `max` until nothing is left, as the host does; the steps it took.
fn fill_all(core: &Core, max: usize) -> Vec<FillStep> {
  let mut cursor = FillCursor::default();
  let mut steps = Vec::new();
  loop {
    let step = core.fill_details(&mut cursor, max).unwrap();
    steps.push(step);
    assert!(steps.len() <= 10_000, "a run ends");
    if step.left == 0 {
      return steps;
    }
  }
}

fn unread(core: &Core) -> i64 {
  sql(core)
    .query_row("SELECT count(*) FROM tracks WHERE codec IS NULL", [], |r| r.get(0))
    .unwrap()
}

#[test]
fn a_new_library_takes_its_dates_from_the_files() {
  let root = tempfile::tempdir().unwrap();
  let report = soundhood_core::fixtures::generate(root.path(), &Default::default()).unwrap();
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  let tracks = by_rel(&core, &core.scan().unwrap());
  for fx in &report.tracks {
    let t = &tracks[&fx.rel];
    assert_eq!((t.added_at, t.year), (fx.added_at, fx.year), "{}", fx.rel);
  }
}

#[test]
fn an_older_index_gets_the_dates_at_its_next_refresh_once() {
  let (root, _, report) = fixture_lib(12, false);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  core.scan().unwrap();
  // What every index before this version holds: the day it was made, for every song.
  let made = now();
  let older_index = || {
    sql(&core).execute("UPDATE tracks SET added_at = ?1", [made]).unwrap();
    sql(&core)
      .execute("DELETE FROM meta WHERE k = 'added_dates'", [])
      .unwrap();
  };
  older_index();
  let old = made - 400 * DAY;
  for t in &report.tracks {
    set_mtime(&core.lib.abs(&rel(&t.rel)), old);
  }
  let ids = |core: &Core| -> Vec<(i64, String)> {
    let c = sql(core);
    let mut stmt = c.prepare("SELECT id, rel_path FROM tracks ORDER BY id").unwrap();
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
  };
  let before = ids(&core);
  assert!(core.scan().unwrap().iter().all(|t| t.added_at == old));
  assert_eq!(ids(&core), before);

  // A file time before 2000 or in the future is no date, and that was it: a file whose time changes
  // afterwards keeps its date, in both directions.
  let (first, second) = (rel(&report.tracks[0].rel), rel(&report.tracks[1].rel));
  set_mtime(&core.lib.abs(&first), 315_532_800);
  set_mtime(&core.lib.abs(&second), made + 3600);
  let third = rel(&report.tracks[2].rel);
  set_mtime(&core.lib.abs(&third), old - 900 * DAY);
  assert!(core.scan().unwrap().iter().all(|t| t.added_at == old));
  core.rebuild_index().unwrap();
  assert!(core.tracks().unwrap().iter().all(|t| t.added_at == old));

  // A folder that is empty at that refresh (a drive that is away) dates nothing.
  older_index();
  let (files, away) = (core.lib.root.join("Ambient"), core.lib.root.join(".away"));
  let others: Vec<PathBuf> = std::fs::read_dir(&core.lib.root)
    .unwrap()
    .map(|e| e.unwrap().path())
    .filter(|p| *p != files && !p.file_name().unwrap().to_string_lossy().starts_with(['_', '.']))
    .collect();
  std::fs::create_dir(&away).unwrap();
  for p in others.iter().chain([&files]) {
    std::fs::rename(p, away.join(p.file_name().unwrap())).unwrap();
  }
  assert!(core.scan().unwrap().is_empty());
  for p in others.iter().chain([&files]) {
    std::fs::rename(away.join(p.file_name().unwrap()), p).unwrap();
  }
  let back = by_rel(&core, &core.scan().unwrap());
  assert_eq!(back[report.tracks[5].rel.as_str()].added_at, old);
}

/// An older file copied in today was added today, not when it was last changed: its creation time where
/// the platform keeps one, else the moment it was first seen. Only the songs an index starts with are
/// dated by their files.
#[test]
fn an_older_file_copied_in_later_was_added_then() {
  let (root, _, report) = fixture_lib(12, false);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  core.scan().unwrap();
  let old = 1_340_000_000; // June 2012
  let from = core.lib.abs(&track_with_ext(&report, "mp3"));
  let copied = rel("Ambient/Copied Today.mp3");
  let started = now();
  std::fs::copy(from, core.lib.abs(&copied)).unwrap();
  set_mtime(&core.lib.abs(&copied), old);
  let at = one(&core, &copied).added_at;
  assert!((started - 2..=now()).contains(&at), "{at}");
  // It keeps that date at every later refresh and through a rebuild.
  assert_eq!(one(&core, &copied).added_at, at);
  core.rebuild_index().unwrap();
  assert_eq!(one(&core, &copied).added_at, at);
  // An index made afresh only has the file to go by.
  let fresh = tempfile::tempdir().unwrap();
  assert_eq!(one(&open(root.path(), fresh.path(), None), &copied).added_at, old);
}

/// The whole life of a song: a tag edit renews both file times, and no later change may make the song
/// newer than it was.
#[test]
fn an_edit_a_move_a_delete_an_undo_and_a_rebuild_never_make_a_song_newer() {
  for ext in ["m4a", "mp3", "flac"] {
    let (root, _, report) = fixture_lib(24, false);
    let app = tempfile::tempdir().unwrap();
    let core = open(root.path(), app.path(), None);
    let at = track_with_ext(&report, ext);
    let old = now() - 900 * DAY;
    set_mtime(&core.lib.abs(&at), old);
    assert_eq!(one(&core, &at).added_at, old, "{ext}: at first");

    let (edited, _) = core.write_tags(&core.lib.abs(&at), "New Title", "Someone").unwrap();
    assert_eq!(edited.added_at, old, "{ext}: a tag edit");
    assert!(
      fs::stamp(&core.lib.abs(&at)).unwrap().0 > old + DAY,
      "the edit renews the file's time"
    );

    let (moved, _) = core.move_track(&core.lib.abs(&at), "Evenings Two").unwrap();
    assert_eq!(moved.added_at, old, "{ext}: a move");
    core.undo_last().unwrap();
    assert_eq!(one(&core, &at).added_at, old, "{ext}: the move undone");

    core.delete_track(&core.lib.abs(&at)).unwrap();
    assert!(!by_rel(&core, &core.scan().unwrap()).contains_key(at.as_str()));
    core.undo_last().unwrap();
    assert_eq!(one(&core, &at).added_at, old, "{ext}: deleted and brought back");

    core.rebuild_index().unwrap();
    assert_eq!(one(&core, &at).added_at, old, "{ext}: a rebuild");
    core.undo_last().unwrap(); // the tag edit
    assert_eq!(one(&core, &at).added_at, old, "{ext}: the edit undone");

    // Renamed and moved outside the app.
    let outside = at.parent().unwrap().join(&format!("Renamed outside.{ext}")).unwrap();
    std::fs::rename(core.lib.abs(&at), core.lib.abs(&outside)).unwrap();
    assert_eq!(one(&core, &outside).added_at, old, "{ext}: renamed outside the app");

    // Gone at one refresh (a drive that was away) and back at the next, with a rebuild between.
    let away = root.path().join(".away");
    std::fs::rename(core.lib.abs(&outside), &away).unwrap();
    core.scan().unwrap();
    core.rebuild_index().unwrap();
    std::fs::rename(&away, core.lib.abs(&outside)).unwrap();
    assert_eq!(one(&core, &outside).added_at, old, "{ext}: away and back");
  }
}

/// The index is a cache: one made afresh after a tag edit still finds when the song was added, where
/// the platform lets a file keep its creation time.
#[cfg(windows)]
#[test]
fn an_index_made_afresh_after_an_edit_finds_the_creation_time() {
  use std::os::windows::fs::FileTimesExt;
  let (root, _, report) = fixture_lib(12, false);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  let at = track_with_ext(&report, "m4a");
  let abs = core.lib.abs(&at);
  let old = now() - 900 * DAY;
  let f = std::fs::OpenOptions::new().write(true).open(&abs).unwrap();
  let created = UNIX_EPOCH + Duration::from_secs(old as u64);
  f.set_times(std::fs::FileTimes::new().set_created(created)).unwrap();
  drop(f);
  core.scan().unwrap();
  core.write_tags(&abs, "Edited", "Someone").unwrap();
  let fresh = tempfile::tempdir().unwrap();
  assert_eq!(one(&open(root.path(), fresh.path(), None), &at).added_at, old);
}

#[test]
fn another_file_under_a_removed_name_gets_its_own_date() {
  let (root, _, report) = fixture_lib(12, false);
  let app = tempfile::tempdir().unwrap();
  let core = open(root.path(), app.path(), None);
  let at = track_with_ext(&report, "m4a");
  let abs = core.lib.abs(&at);
  set_mtime(&abs, now() - 900 * DAY);
  core.scan().unwrap();
  core.write_tags(&abs, "Edited", "Someone").unwrap();
  std::fs::remove_file(&abs).unwrap();
  core.scan().unwrap();

  let other = core.lib.abs(&track_with_ext(&report, "mp3"));
  std::fs::copy(other, &abs).unwrap();
  set_mtime(&abs, now() - 2 * DAY);
  let added = one(&core, &at).added_at;
  // Windows gives a name that is made again within 15 s its old creation time back.
  assert!(added > now() - DAY, "{added}");
}

/// A lock (or a hiccup of the drive) partway through a file looks like a broken file to the tag reader.
/// The song is left for a later run, never marked as unreadable.
#[cfg(windows)]
#[test]
fn a_passing_read_error_does_not_mark_a_song_as_unreadable() {
  use std::os::windows::io::AsRawHandle;
  #[link(name = "kernel32")]
  extern "system" {
    fn LockFile(file: *mut std::ffi::c_void, at: u32, at_high: u32, len: u32, len_high: u32) -> i32;
  }
  let (s, core) = seeded(24);
  core.scan().unwrap();
  let locked: Vec<RelPath> = ["mp3", "m4a", "flac"]
    .map(|ext| track_with_ext(&s.report, ext))
    .to_vec();
  let holders: Vec<std::fs::File> = locked
    .iter()
    .map(|r| {
      let abs = core.lib.abs(r);
      let f = std::fs::OpenOptions::new().read(true).write(true).open(&abs).unwrap();
      let len = f.metadata().unwrap().len() as u32;
      // SAFETY: the handle is open for the call; the locked range ends with the file.
      assert_ne!(unsafe { LockFile(f.as_raw_handle(), len - 64, 0, 64, 0) }, 0);
      f
    })
    .collect();
  let steps = fill_all(&core, 10);
  let sum = |f: fn(&FillStep) -> usize| steps.iter().map(f).sum::<usize>();
  assert_eq!(sum(|s| s.unreadable), 0);
  drop(holders);
  // Whatever could not be read is read by the next run.
  fill_all(&core, 10);
  assert_eq!(unread(&core), 0);
  assert_eq!(core.tracks().unwrap(), s.want);
}

#[test]
fn seeded_rows_are_listed_without_a_read_and_filled_in_steps() {
  let (s, core) = seeded(50);
  let first = core.scan().unwrap();
  assert_eq!(unread(&core), 50, "the first list opened no file");
  assert!(first.iter().all(|t| t.year.is_none()));
  // The dates of the files are there at once.
  for (t, w) in first.iter().zip(&s.want) {
    assert_eq!((&t.path, t.added_at), (&w.path, w.added_at));
  }

  let steps = fill_all(&core, 8);
  assert_eq!(steps.len(), 7);
  assert_eq!(steps.iter().map(|s| s.read).sum::<usize>(), 50);
  assert!(steps.windows(2).all(|w| w[1].left < w[0].left));
  assert_eq!(
    core.tracks().unwrap(),
    s.want,
    "as if every file had been read at first"
  );
  assert_eq!(unread(&core), 0);
  // Nothing is left for another run, and the refresh has nothing to read either.
  assert_eq!(fill_all(&core, 8), [FillStep::default()]);
  assert_eq!(core.scan().unwrap(), s.want);

  // The whole row was filled, artist credits included, and the search tables agree with it.
  let c = sql(&core);
  let uncredited: i64 = c
    .query_row(
      "SELECT count(*) FROM tracks t WHERE t.artist <> ''
         AND NOT EXISTS (SELECT 1 FROM track_artists a WHERE a.track_id = t.id)",
      [],
      |r| r.get(0),
    )
    .unwrap();
  assert_eq!(uncredited, 0);
  for table in ["tracks_fts", "tracks_tri"] {
    c.execute(
      &format!("INSERT INTO {table}({table}, rank) VALUES ('integrity-check', 1)"),
      [],
    )
    .unwrap();
  }
}

#[test]
fn a_run_that_was_cut_off_goes_on_at_the_next_start() {
  let (s, core) = seeded(50);
  core.scan().unwrap();
  let mut cursor = FillCursor::default();
  let step = core.fill_details(&mut cursor, 20).unwrap();
  assert_eq!((step.read, step.left), (20, 30));
  drop(core); // the app is closed

  let core = open(s.root.path(), s.app.path(), None);
  let listed = core.scan().unwrap();
  assert_eq!(unread(&core), 30, "what was read stays read");
  let have = listed.iter().filter(|t| t.year.is_some()).count();
  assert!((1..=20).contains(&have), "{have}");
  let steps = fill_all(&core, 20);
  assert_eq!(steps.iter().map(|s| s.read).sum::<usize>(), 30);
  assert_eq!(core.tracks().unwrap(), s.want);
}

#[test]
fn files_that_cannot_be_read_keep_their_row_and_are_not_tried_again_and_again() {
  let (s, core) = seeded(24);
  core.scan().unwrap();
  let before = by_rel(&core, &s.want);
  let broken = rel(&s.report.tracks[4].rel);
  let gone = rel(&s.report.tracks[5].rel);
  let touched = rel(&s.report.tracks[6].rel);
  // Same size, same time, no audio file any more.
  let abs = core.lib.abs(&broken);
  let (mtime, size) = fs::stamp(&abs).unwrap();
  std::fs::write(&abs, vec![0u8; size as usize]).unwrap();
  set_mtime(&abs, mtime);
  std::fs::remove_file(core.lib.abs(&gone)).unwrap();
  set_mtime(&core.lib.abs(&touched), now() - 5 * DAY);

  let steps = fill_all(&core, 10);
  let sum = |f: fn(&FillStep) -> usize, steps: &[FillStep]| steps.iter().map(f).sum::<usize>();
  assert_eq!(sum(|s| s.read, &steps), 21);
  assert_eq!(sum(|s| s.unreadable, &steps), 1);
  assert_eq!(sum(|s| s.later, &steps), 2);
  // The broken file keeps what the seed gave it.
  let after = by_rel(&core, &core.tracks().unwrap());
  let (b, w) = (&after[broken.as_str()], &before[broken.as_str()]);
  assert_eq!(
    (&b.title, &b.artist, b.duration_secs),
    (&w.title, &w.artist, w.duration_secs)
  );

  // Another run visits the two that were left, once each, and not the broken one.
  let steps = fill_all(&core, 10);
  assert_eq!(steps.len(), 1);
  assert_eq!((steps[0].later, steps[0].unreadable, steps[0].left), (2, 0, 0));
  // The refresh settles both: one is gone, the other is read because it changed.
  core.scan().unwrap();
  assert_eq!(unread(&core), 0);
}

#[test]
fn an_edit_while_the_run_is_busy_is_never_overwritten() {
  let (s, core) = seeded(24);
  core.scan().unwrap();
  let mut cursor = FillCursor::default();
  core.fill_details(&mut cursor, 4).unwrap();
  // A song the run has not reached yet.
  let c = sql(&core);
  let path: String = c
    .query_row(
      "SELECT rel_path FROM tracks WHERE codec IS NULL AND rel_path LIKE '%.m4a' ORDER BY id DESC LIMIT 1",
      [],
      |r| r.get(0),
    )
    .unwrap();
  let at = rel(&path);
  let (edited, _) = core
    .write_tags(&core.lib.abs(&at), "Edited meanwhile", "Someone")
    .unwrap();
  let year = by_rel(&core, &s.want)[&path].year;
  assert_eq!(edited.year, year, "the edit's own re-read fills the row");
  while core.fill_details(&mut cursor, 4).unwrap().left > 0 {}
  let t = &by_rel(&core, &core.tracks().unwrap())[&path];
  assert_eq!((t.title.as_str(), t.year), ("Edited meanwhile", year));
  assert_eq!(unread(&core), 0);
}

/// A library of 2,400 files, seeded: the first list, the whole background read, and how long a list
/// or an edit has to wait while it runs. The numbers are printed (`-- --nocapture`); the bounds are
/// wide, for a slow test machine.
#[test]
fn the_background_read_of_2400_files_holds_nothing_up() {
  let (root, _, report) = fixture_lib(50, true);
  let sources: Vec<PathBuf> = report.tracks.iter().map(|t| rel(&t.rel).to_abs(root.path())).collect();
  let mut n = sources.len();
  for folder in 0.. {
    if n >= 2400 {
      break;
    }
    let dir = root.path().join(format!("Bulk {folder:02}"));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, src) in sources.iter().enumerate().take(2400 - n) {
      let ext = src.extension().unwrap().to_string_lossy();
      let to = dir.join(format!("Track {i:03} - Artist {folder}.{ext}"));
      std::fs::copy(src, &to).unwrap();
      age(&to);
      n += 1;
    }
  }
  let full = tempfile::tempdir().unwrap();
  let core = open(root.path(), full.path(), None);
  let started = Instant::now();
  let want = core.scan().unwrap();
  let read_first = started.elapsed();
  drop(core);
  assert_eq!(want.len(), 2400);

  let app = tempfile::tempdir().unwrap();
  let cache = app.path().join("cache");
  write_legacy_cache(root.path(), &cache, &want);
  let core = open(root.path(), app.path(), Some(&cache));
  let started = Instant::now();
  assert_eq!(core.scan().unwrap().len(), 2400);
  let first_list = started.elapsed();
  assert_eq!(unread(&core), 2400);

  let done = AtomicBool::new(false);
  let edit = core.lib.abs(&track_with_ext(&report, "m4a"));
  let (run, slowest_step, lists, edits) = std::thread::scope(|scope| {
    let lists = scope.spawn(|| {
      let mut slowest = Duration::ZERO;
      while !done.load(Ordering::SeqCst) {
        let t = Instant::now();
        assert_eq!(core.tracks().unwrap().len(), 2400);
        slowest = slowest.max(t.elapsed());
        std::thread::sleep(Duration::from_millis(20));
      }
      slowest
    });
    let edits = scope.spawn(|| {
      let mut slowest = Duration::ZERO;
      for i in 0..10 {
        if done.load(Ordering::SeqCst) {
          break;
        }
        let t = Instant::now();
        core.write_tags(&edit, &format!("Edit {i}"), "Someone").unwrap();
        slowest = slowest.max(t.elapsed());
        std::thread::sleep(Duration::from_millis(20));
      }
      slowest
    });
    let started = Instant::now();
    let mut slowest = Duration::ZERO;
    let mut cursor = FillCursor::default();
    loop {
      let t = Instant::now();
      let step = core.fill_details(&mut cursor, 16).unwrap();
      slowest = slowest.max(t.elapsed());
      if step.left == 0 {
        break;
      }
    }
    let run = started.elapsed();
    done.store(true, Ordering::SeqCst);
    (run, slowest, lists.join().unwrap(), edits.join().unwrap())
  });
  assert_eq!(unread(&core), 0);
  let started = Instant::now();
  core.scan().unwrap();
  let refresh = started.elapsed();
  // The same edit with nothing running beside it.
  let started = Instant::now();
  core.write_tags(&edit, "Edit alone", "Someone").unwrap();
  let alone = started.elapsed();
  eprintln!(
    "dates timing, 2,400 files ({} build): first list when every file is read {read_first:?}, first list of a seeded \
     index {first_list:?}, refresh afterwards {refresh:?}; background read {run:?} in steps of 16 (slowest step \
     {slowest_step:?}); while it runs: slowest list {lists:?}, slowest tag edit {edits:?} (alone {alone:?})",
    if cfg!(debug_assertions) { "debug" } else { "release" },
  );
  assert!(first_list < read_first.max(Duration::from_secs(2)), "{first_list:?}");
  assert!(lists < Duration::from_secs(2), "{lists:?}");
  assert!(edits < Duration::from_secs(5), "{edits:?}");
}
