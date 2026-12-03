//! "Clean up song files" (Settings, Tools): the scan, the run and Stop. The work is the core's
//! (`Core::clean_scan`, `Core::clean_run`); here are the commands, the progress events, the one
//! flag Stop sets, and the titles the newest scan proposed: the page names the songs it ticked, what is written
//! is what the scan said. One scan or run at a time.

use crate::paths::{clean_root, root_key};
use crate::state::{emit_change, reason, with_core};
use serde::{Deserialize, Serialize};
use soundhood_core::api::Core;
use soundhood_core::ingest::{
  BatchReport, ChangeSummary, CleanOptions, CleanReport, CleanScan, TitleChange, TitleProposal,
};
use soundhood_core::tags::CleanKind;
use soundhood_core::RelPath;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_soundhood_ytdl::YtdlExt;

/// How far a scan, a run or the undo of a run (or of an enrichment) is: files done, files in all.
pub const PROGRESS_EVENT: &str = "clean:progress";
/// The shortest time between two progress events.
const EVERY: Duration = Duration::from_millis(100);

/// Said when the page names a title no scan of this session proposed (the app was started again since).
const CHECK_AGAIN: &str = "The titles have to be checked again first";

/// Tauri-managed: whether a scan or a run is going, whether it was asked to stop, and what was proposed.
#[derive(Default)]
pub struct Cleaning {
  busy: Arc<AtomicBool>,
  stop: Arc<AtomicBool>,
  /// The titles of the newest whole scan, by library.
  titles: Arc<Mutex<HashMap<String, Vec<TitleProposal>>>>,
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

  fn titles(&self) -> MutexGuard<'_, HashMap<String, Vec<TitleProposal>>> {
    self.titles.lock().unwrap_or_else(PoisonError::into_inner)
  }
}

/// The library `dir` names, as a key.
fn library_key(dir: &str) -> String {
  root_key(&clean_root(dir))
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

/// Looks for extras, and for titles that came from a video, in every song file. Writes nothing.
#[tauri::command]
pub async fn clean_scan(
  app: AppHandle,
  cleaning: State<'_, Cleaning>,
  library_dir: String,
) -> Result<CleanScan, String> {
  let turn = cleaning.begin()?;
  let key = library_key(&library_dir);
  let scan = with_core(&app, library_dir, move |app, core| {
    core
      .clean_scan(&reporter(app), &|| turn.stop.load(Ordering::SeqCst))
      .map_err(reason)
  })
  .await?;
  if !scan.stopped {
    cleaning.titles().insert(key, scan.titles.clone());
  }
  Ok(scan)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CleanArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  kinds: Vec<CleanKind>,
  /// The ticked titles: the paths of their proposals in the newest scan.
  #[serde(default)]
  titles: Vec<String>,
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

/// Takes the extras of these kinds out of the song files and writes the ticked titles, as one change.
#[tauri::command]
pub async fn clean_run(app: AppHandle, cleaning: State<'_, Cleaning>, args: CleanArgs) -> Result<CleanReport, String> {
  let turn = cleaning.begin()?;
  let found = cleaning.titles().get(&library_key(&args.library_dir)).cloned();
  let titles = ticked(&args.titles, &found.unwrap_or_default())?;
  with_core(&app, args.library_dir.clone(), move |app, core| {
    let _screen = ScreenOn::new(app);
    run_clean(
      core,
      &args,
      titles,
      &reporter(app),
      &|| turn.stop.load(Ordering::SeqCst),
      |r| emit_change(app, r),
    )
  })
  .await
}

/// The changes of the ticked titles: each must be one the scan proposed.
fn ticked(paths: &[String], found: &[TitleProposal]) -> Result<Vec<TitleChange>, String> {
  let by_path: HashMap<&str, &TitleProposal> = found.iter().map(|p| (p.path.as_str(), p)).collect();
  let changes = paths.iter().map(|p| by_path.get(p.as_str()).and_then(|t| t.change()));
  let changes: Option<Vec<TitleChange>> = changes.collect();
  changes.ok_or_else(|| CHECK_AGAIN.to_string())
}

/// `clean_run`: at least one kind or one title, and only files inside the library.
pub(crate) fn run_clean(
  core: &Core,
  args: &CleanArgs,
  titles: Vec<TitleChange>,
  progress: &(dyn Fn(usize, usize) + Sync),
  stop: &(dyn Fn() -> bool + Sync),
  emit: impl FnOnce(&BatchReport),
) -> Result<CleanReport, String> {
  if args.kinds.is_empty() && titles.is_empty() {
    return Err("Nothing is chosen to clean up".into());
  }
  let inside = |p: &String| core.rel(&PathBuf::from(p)).ok();
  let opts = CleanOptions {
    kinds: args.kinds.clone(),
    titles,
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
      titles: Vec::new(),
      playing: None,
      only: None,
      batch: None,
    }
  }

  fn run(core: &Core, args: &CleanArgs) -> (Result<CleanReport, String>, Option<bool>) {
    run_with(core, args, Vec::new())
  }

  fn run_with(core: &Core, args: &CleanArgs, titles: Vec<TitleChange>) -> (Result<CleanReport, String>, Option<bool>) {
    let sent = Cell::new(None);
    let r = run_clean(core, args, titles, &|_, _| {}, &|| false, |r| {
      sent.set(Some(changed(r)))
    });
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
      "Nothing is chosen to clean up"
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

  /// The page names songs; the titles are the scan's, and one it did not propose is refused.
  #[test]
  fn ticked_titles_are_the_scans_own() {
    let (_tmp, core) = library();
    let found = core.clean_scan(&|_, _| {}, &|| false).unwrap().titles;
    assert!(!found.is_empty(), "the fixture has a video's title");
    let path = found[0].path.clone();
    assert_eq!(ticked(&[], &found), Ok(Vec::new()));
    assert_eq!(ticked(std::slice::from_ref(&path), &[]), Err(CHECK_AGAIN.to_string()));
    let odd = [path.clone(), "../elsewhere.m4a".to_string()];
    assert_eq!(ticked(&odd, &found), Err(CHECK_AGAIN.to_string()));
    let titles = ticked(std::slice::from_ref(&path), &found).unwrap();
    let (r, sent) = run_with(&core, &args(&core, &[]), titles);
    let r = r.unwrap();
    assert_eq!((r.titles.len(), r.cleaned.len(), sent), (1, 0, Some(true)));
    assert_eq!((&r.titles[0].path, &r.titles[0].title), (&path, &found[0].title));
    assert_eq!(core.last_clean().unwrap().unwrap().batch, r.report.batch);
    core.undo_batch(&r.report.batch).unwrap();
    assert_eq!(core.clean_scan(&|_, _| {}, &|| false).unwrap().titles, found);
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
