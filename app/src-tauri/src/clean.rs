//! "Clean up song files" (Settings, Tools): the scan, the run and Stop. The work is the core's
//! (`Core::clean_scan`, `Core::clean_run`); here are the commands, the progress events and the one
//! flag Stop sets. One scan or run at a time.

use crate::state::{emit_change, reason, with_core};
use serde::{Deserialize, Serialize};
use soundhood_core::api::Core;
use soundhood_core::ingest::{BatchReport, ChangeSummary, CleanOptions, CleanReport, CleanScan};
use soundhood_core::tags::CleanKind;
use soundhood_core::RelPath;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_soundhood_ytdl::YtdlExt;

/// How far a scan, a run or the undo of a run (or of an enrichment) is: files done, files in all.
pub const PROGRESS_EVENT: &str = "clean:progress";
/// The shortest time between two progress events.
const EVERY: Duration = Duration::from_millis(100);

/// Tauri-managed: whether a scan or a run is going, and whether it was asked to stop.
#[derive(Default)]
pub struct Cleaning {
  busy: Arc<AtomicBool>,
  stop: Arc<AtomicBool>,
}

/// Held while a scan or a run goes; the next one may start when it is dropped.
struct Turn {
  busy: Arc<AtomicBool>,
  stop: Arc<AtomicBool>,
}

impl Cleaning {
  fn begin(&self) -> Result<Turn, String> {
    if self.busy.swap(true, Ordering::SeqCst) {
      return Err("a clean-up is running already".into());
    }
    self.stop.store(false, Ordering::SeqCst);
    Ok(Turn {
      busy: self.busy.clone(),
      stop: self.stop.clone(),
    })
  }
}

impl Drop for Turn {
  fn drop(&mut self) {
    self.busy.store(false, Ordering::SeqCst);
  }
}

#[derive(Clone, Serialize)]
struct Progress {
  done: usize,
  total: usize,
}

/// Sends progress events, at most one per [`EVERY`] and always the first and the last.
fn reporter(app: &AppHandle) -> impl Fn(usize, usize) + Sync + '_ {
  let last: Mutex<Option<Instant>> = Mutex::new(None);
  move |done, total| {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    if done < total && last.is_some_and(|t| t.elapsed() < EVERY) {
      return;
    }
    *last = Some(Instant::now());
    drop(last);
    let _ = app.emit(PROGRESS_EVENT, Progress { done, total });
  }
}

/// Keeps the phone's screen on while it lives: with the screen off Android may put the app to sleep, and a
/// run over the library would stand still. Nothing on a PC.
pub(crate) struct ScreenOn(AppHandle);

impl ScreenOn {
  pub(crate) fn new(app: &AppHandle) -> ScreenOn {
    app.ytdl().keep_screen_on(true);
    ScreenOn(app.clone())
  }
}

impl Drop for ScreenOn {
  fn drop(&mut self) {
    self.0.ytdl().keep_screen_on(false);
  }
}

/// How far the undo of a clean-up or an enrichment is, as a run says it, with the screen kept on while it
/// goes. An undo of anything else never calls it.
pub(crate) fn undo_progress(app: &AppHandle) -> impl Fn(usize, usize) + Sync + '_ {
  let report = reporter(app);
  let screen: Mutex<Option<ScreenOn>> = Mutex::new(None);
  move |done, total| {
    let mut screen = screen.lock().unwrap_or_else(PoisonError::into_inner);
    if screen.is_none() {
      *screen = Some(ScreenOn::new(app));
    }
    drop(screen);
    report(done, total);
  }
}

/// Looks for extras in every song file. Writes nothing.
#[tauri::command]
pub async fn clean_scan(
  app: AppHandle,
  cleaning: State<'_, Cleaning>,
  library_dir: String,
) -> Result<CleanScan, String> {
  let turn = cleaning.begin()?;
  with_core(&app, library_dir, move |app, core| {
    core
      .clean_scan(&reporter(app), &|| turn.stop.load(Ordering::SeqCst))
      .map_err(reason)
  })
  .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct CleanArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  kinds: Vec<CleanKind>,
  /// The song playing now: left alone ("playing now").
  #[serde(default)]
  playing: Option<String>,
  /// Only these files; without it the whole library.
  #[serde(default)]
  only: Option<Vec<String>>,
  /// The clean-up this one goes on with, so one Undo takes both back.
  #[serde(default)]
  batch: Option<String>,
}

/// Takes the extras of these kinds out of the song files, as one change.
#[tauri::command]
pub async fn clean_run(app: AppHandle, cleaning: State<'_, Cleaning>, args: CleanArgs) -> Result<CleanReport, String> {
  let turn = cleaning.begin()?;
  with_core(&app, args.library_dir.clone(), move |app, core| {
    let _screen = ScreenOn::new(app);
    run_clean(
      core,
      &args,
      &reporter(app),
      &|| turn.stop.load(Ordering::SeqCst),
      |r| emit_change(app, r),
    )
  })
  .await
}

/// `clean_run`: at least one kind, and only files inside the library.
pub(crate) fn run_clean(
  core: &Core,
  args: &CleanArgs,
  progress: &(dyn Fn(usize, usize) + Sync),
  stop: &(dyn Fn() -> bool + Sync),
  emit: impl FnOnce(&BatchReport),
) -> Result<CleanReport, String> {
  if args.kinds.is_empty() {
    return Err("Nothing is chosen to remove".into());
  }
  let inside = |p: &String| core.rel(&PathBuf::from(p)).ok();
  let opts = CleanOptions {
    kinds: args.kinds.clone(),
    protected: args.playing.iter().filter_map(inside).collect(),
    only: args
      .only
      .as_ref()
      .map(|paths| paths.iter().filter_map(inside).collect::<Vec<RelPath>>()),
    batch: args.batch.clone(),
  };
  let report = core.clean_run(&opts, progress, stop).map_err(reason)?;
  emit(&report.report);
  Ok(report)
}

/// Stop: a scan ends at once, a run after the file it is at.
#[tauri::command]
pub fn clean_stop(app: AppHandle) {
  app.state::<Cleaning>().stop.store(true, Ordering::SeqCst);
}

/// The newest clean-up that can still be undone; `null` when none.
#[tauri::command]
pub async fn clean_last(app: AppHandle, library_dir: String) -> Result<Option<ChangeSummary>, String> {
  with_core(&app, library_dir, |_, core| core.last_clean().map_err(reason)).await
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::state::changed;
  use soundhood_core::fixtures::{generate, FixtureSpec};
  use std::cell::Cell;

  fn library() -> (tempfile::TempDir, Core) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let spec = FixtureSpec {
      tracks: 24,
      ..FixtureSpec::default()
    };
    generate(&root, &spec).unwrap();
    let (core, _) = Core::open(&root, &tmp.path().join("data"), None).unwrap();
    core.scan().unwrap();
    (tmp, core)
  }

  fn args(core: &Core, kinds: &[CleanKind]) -> CleanArgs {
    CleanArgs {
      library_dir: core.lib.root.to_string_lossy().into_owned(),
      kinds: kinds.to_vec(),
      playing: None,
      only: None,
      batch: None,
    }
  }

  fn run(core: &Core, args: &CleanArgs) -> (Result<CleanReport, String>, Option<bool>) {
    let sent = Cell::new(None);
    let r = run_clean(core, args, &|_, _| {}, &|| false, |r| sent.set(Some(changed(r))));
    (r, sent.get())
  }

  #[test]
  fn a_run_is_one_change_the_ui_is_told_about_and_can_undo() {
    let (_tmp, core) = library();
    let (r, sent) = run(&core, &args(&core, &CleanKind::ALL));
    let r = r.unwrap();
    assert!(!r.cleaned.is_empty());
    assert_eq!(sent, Some(true));
    assert_eq!(core.last_clean().unwrap().unwrap().batch, r.report.batch);
    // A second run finds nothing: no change to tell about.
    let (again, sent) = run(&core, &args(&core, &CleanKind::ALL));
    assert!(again.unwrap().cleaned.is_empty());
    assert_eq!(sent, Some(false));
    core.undo_batch(&r.report.batch).unwrap();
    assert!(core.last_clean().unwrap().is_none());
  }

  #[test]
  fn no_kind_is_refused_and_paths_outside_the_library_are_ignored() {
    let (tmp, core) = library();
    assert_eq!(
      run(&core, &args(&core, &[])).0.unwrap_err(),
      "Nothing is chosen to remove"
    );
    let outside = tmp.path().join("elsewhere.m4a").to_string_lossy().into_owned();
    let a = CleanArgs {
      playing: Some(outside.clone()),
      only: Some(vec![outside]),
      batch: Some("no such batch".into()),
      ..args(&core, &CleanKind::ALL)
    };
    let r = run(&core, &a).0.unwrap();
    assert_eq!((r.total, r.cleaned.len()), (0, 0));
  }

  #[test]
  fn one_at_a_time_and_stop_is_forgotten_by_the_next() {
    let c = Cleaning::default();
    let turn = c.begin().unwrap();
    assert!(c.begin().is_err());
    c.stop.store(true, Ordering::SeqCst);
    drop(turn);
    let turn = c.begin().unwrap();
    assert!(!turn.stop.load(Ordering::SeqCst));
  }
}
