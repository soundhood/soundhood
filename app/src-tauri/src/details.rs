//! The background read: the details (the year among them) of songs whose index row was seeded from
//! the old tag cache without opening the file. Started after a scan, one run per library at a time, a
//! few files per step with a pause between, so the window, an edit and a refresh never wait for it.
//! What it read is told to the UI with `core:details`, at most every few seconds and at its end; the
//! UI then asks `list_tracks`. A run that is cut off (the app closes) goes on after the next scan.

use crate::paths::{clean_root, root_key};
use crate::state::{log, reason, with_core, Cores};
use serde::Serialize;
use soundhood_core::api::Core;
use soundhood_core::index::FillCursor;
use soundhood_core::Track;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Emitted when the background read has new details for the UI to list.
pub const DETAILS_EVENT: &str = "core:details";

/// The list the scan returned is drawn, with its covers, before the first file is read.
const FIRST_PAUSE: Duration = Duration::from_millis(1500);
/// Between steps: an edit or a refresh gets its turn, and a slow phone stays responsive.
const STEP_PAUSE: Duration = Duration::from_millis(15);
/// Files per step.
const STEP: usize = 8;
/// The shortest time between two events of one run.
const NOTE_EVERY: Duration = Duration::from_secs(15);

/// What `core:details` carries: the library folder as the UI passed it, and how many songs the run
/// read since the event before and still has before it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DetailsNote {
  pub dir: String,
  pub read: usize,
  pub left: usize,
}

/// Tauri-managed: the libraries (by root key) with a run going.
#[derive(Default)]
pub struct Details {
  running: Mutex<HashSet<String>>,
}

impl Details {
  fn running(&self) -> MutexGuard<'_, HashSet<String>> {
    self.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  /// Takes the run for this library; false when one is going.
  fn begin(&self, key: &str) -> bool {
    self.running().insert(key.to_string())
  }

  fn end(&self, key: &str) {
    self.running().remove(key);
  }
}

/// The tracks as the index holds them now, without a disk walk: what the UI asks after `core:details`.
#[tauri::command]
pub async fn list_tracks(app: AppHandle, dir: String) -> Result<Vec<Track>, String> {
  with_core(&app, dir, |_, core| core.tracks().map_err(reason)).await
}

/// Gives a run back however it ends, a panic included.
struct End(AppHandle, String);

impl Drop for End {
  fn drop(&mut self) {
    self.0.state::<Details>().end(&self.1);
  }
}

/// Starts a run for the library at `dir` on a thread of its own; nothing when one is going. A library
/// with nothing to read ends its run at once.
pub fn start(app: &AppHandle, dir: String) {
  let key = root_key(&clean_root(&dir));
  if !app.state::<Details>().begin(&key) {
    return;
  }
  let app = app.clone();
  std::thread::spawn(move || {
    let _end = End(app.clone(), key);
    std::thread::sleep(FIRST_PAUSE);
    let Ok(core) = app.state::<Cores>().get(&app, &dir) else {
      return;
    };
    let note = |n: DetailsNote| {
      let _ = app.emit(DETAILS_EVENT, n);
    };
    match run(&core, &dir, NOTE_EVERY, || std::thread::sleep(STEP_PAUSE), note) {
      Ok(0) => {}
      Ok(n) => log(&format!("details read for {n} song(s)")),
      Err(e) => log(&format!("details: stopped until the next scan ({})", reason(e))),
    }
  });
}

/// One run: steps until nothing is left, `pause` between them, `note` at most every `every` and at the
/// end, only when something was read. How many songs it read.
fn run(
  core: &Core,
  dir: &str,
  every: Duration,
  pause: impl Fn(),
  mut note: impl FnMut(DetailsNote),
) -> soundhood_core::Result<usize> {
  let mut cursor = FillCursor::default();
  let (mut total, mut unsaid) = (0, 0);
  let mut said = Instant::now();
  loop {
    let step = core.fill_details(&mut cursor, STEP)?;
    total += step.read;
    unsaid += step.read;
    if unsaid > 0 && (step.left == 0 || said.elapsed() >= every) {
      note(DetailsNote {
        dir: dir.to_string(),
        read: std::mem::take(&mut unsaid),
        left: step.left,
      });
      said = Instant::now();
    }
    if step.left == 0 {
      return Ok(total);
    }
    pause();
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use soundhood_core::fixtures::{generate, FixtureSpec};
  use soundhood_core::fs;
  use std::path::Path;

  /// A generated library of 20 songs, its index seeded from the old tag cache and nothing read.
  fn seeded() -> (tempfile::TempDir, Core) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let spec = FixtureSpec {
      tracks: 20,
      folders: 2,
      playlists: 0,
      messy: false,
    };
    generate(&root, &spec).unwrap();
    let (full, _) = Core::open(&root, &tmp.path().join("full"), None).unwrap();
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let entries: Vec<String> = full
      .scan()
      .unwrap()
      .iter()
      .map(|t| {
        let (mtime, size) = fs::stamp(Path::new(&t.path)).unwrap();
        // Plain names: a Rust string literal is a JSON one.
        format!(
          r#"{:?}: {{"mtime": {mtime}, "size": {size}, "title": {:?}}}"#,
          t.path, t.title
        )
      })
      .collect();
    let index = full.index_path();
    let name = index.file_stem().unwrap().to_string_lossy();
    let json = format!("{{{}}}", entries.join(","));
    std::fs::write(cache.join(format!("{name}.json")), json).unwrap();
    let (core, _) = Core::open(&root, &tmp.path().join("data"), Some(&cache)).unwrap();
    (tmp, core)
  }

  #[test]
  fn a_run_reads_everything_and_tells_the_ui_once_at_the_end() {
    let (_tmp, core) = seeded();
    assert!(core.scan().unwrap().iter().all(|t| t.year.is_none()));
    let pauses = std::cell::Cell::new(0);
    let pause = || pauses.set(pauses.get() + 1);
    let mut notes = Vec::new();
    let read = run(&core, "C:/lib", Duration::from_secs(600), pause, |n| notes.push(n));
    assert_eq!(read.unwrap(), 20);
    assert_eq!(pauses.get(), 2, "20 songs, 8 a step");
    let note = DetailsNote {
      dir: "C:/lib".into(),
      read: 20,
      left: 0,
    };
    assert_eq!(notes, [note]);
    assert!(core.tracks().unwrap().iter().any(|t| t.year.is_some()));
    // Nothing left: no event.
    let again = run(
      &core,
      "C:/lib",
      Duration::ZERO,
      || {},
      |_| panic!("nothing new to tell"),
    );
    assert_eq!(again.unwrap(), 0);
  }

  #[test]
  fn a_long_run_tells_the_ui_on_the_way() {
    let (_tmp, core) = seeded();
    core.scan().unwrap();
    let mut notes = Vec::new();
    run(&core, "C:/lib", Duration::ZERO, || {}, |n| notes.push((n.read, n.left))).unwrap();
    assert_eq!(notes, [(8, 12), (8, 4), (4, 0)]);
  }

  #[test]
  fn one_run_per_library() {
    let d = Details::default();
    assert!(d.begin("a"));
    assert!(!d.begin("a"));
    assert!(d.begin("b"));
    d.end("a");
    assert!(d.begin("a"));
  }
}
