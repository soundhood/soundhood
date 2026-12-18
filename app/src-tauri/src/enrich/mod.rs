//! "Enrich songs" (Settings, Tools), "Enrich new downloads" and the lookup of one song's lyrics (`one`, the Lyrics
//! button of a song without any): lookups on threads of their own, what they found, and the writes the user chose. The lookups are the core's (`enrich`), the writes are the core's
//! (`Core::enrich`); here are the commands, the progress events, the switches and what has to outlive a closed
//! sheet or a restart. Whether anything may go online is read from the settings store here, never taken from
//! the page.

mod found;
pub mod one;
pub mod switches;
#[cfg(test)]
mod tests;

use crate::clean::ScreenOn;
use crate::paths::{clean_root, root_key};
use crate::state::{app_data_dir, emit_change, reason, with_core, Cores};
use found::{Found, FoundSong, FoundView, Lacking, LookupProgress, Pick, SongView, Writing};
use serde::{Deserialize, Serialize};
use soundhood_core::api::Core;
use soundhood_core::enrich::{Allowed, Ask, Cache, Enricher, Stop, StopCode};
use soundhood_core::fixtures::MARKER;
use soundhood_core::ingest::{ChangeSummary, EnrichOptions, EnrichReport, NamedCount};
use soundhood_core::RelPath;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use switches::{Held, Lookups, Permits};
use tauri::{AppHandle, Emitter, Manager, State};

/// How far the look at the songs (before a lookup) is.
pub const LOOK_EVENT: &str = "enrich:look";
/// How far a lookup is.
pub const PROGRESS_EVENT: &str = "enrich:progress";
/// A lookup over the library ended.
pub const ENDED_EVENT: &str = "enrich:ended";
/// How far the writes are: songs done, songs in all.
pub const WRITING_EVENT: &str = "enrich:writing";
/// The shortest time between two events of one kind.
const EVERY: Duration = Duration::from_millis(100);
/// How long a lookup waits for the one of another library to end.
const LET_GO: Duration = Duration::from_secs(30);

pub const RUNNING: &str = "a lookup is running already";
const WRITING: &str = "songs are being enriched already";
/// The test library's songs are made up: nobody could know them.
pub const MADE_UP: &str = "The songs of the test library are made up, so nothing is looked up for them.";
const NOTHING_ASKED: &str = "Nothing is chosen to look up";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
  m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tauri-managed.
#[derive(Default)]
pub struct Enriching {
  permits: Permits,
  /// The lookup over the library that is going, and the newest results.
  lookup: Mutex<Lookup>,
  cancel: Arc<AtomicBool>,
  /// The lookups for new downloads.
  fresh: Mutex<Fresh>,
  cancel_fresh: Arc<AtomicBool>,
  /// The lyrics one song's own lookup found and that are not written yet, by library.
  one: Mutex<HashMap<String, Vec<FoundSong>>>,
  one_busy: Arc<AtomicBool>,
  writing: Arc<AtomicBool>,
  stop_writing: Arc<AtomicBool>,
  /// Which look at the songs is the newest: an older one stops.
  looks: Arc<AtomicU64>,
}

#[derive(Default)]
struct Lookup {
  /// The library (its key) a lookup runs over.
  running: Option<String>,
  progress: LookupProgress,
  /// The newest results, by library.
  found: HashMap<String, Found>,
}

#[derive(Default)]
struct Fresh {
  busy: bool,
  /// Sure results for new downloads that are not written yet, by library and path.
  found: HashMap<String, Vec<FoundSong>>,
}

/// Clears a flag however its work ends, a panic included.
struct Flag(Arc<AtomicBool>);

impl Flag {
  fn take(flag: &Arc<AtomicBool>, taken: &str) -> Result<Flag, String> {
    if flag.swap(true, Ordering::SeqCst) {
      return Err(taken.into());
    }
    Ok(Flag(flag.clone()))
  }
}

impl Drop for Flag {
  fn drop(&mut self) {
    self.0.store(false, Ordering::SeqCst);
  }
}

/// Gives the turn of a library lookup back however it ends.
struct Turn(AppHandle);

impl Drop for Turn {
  fn drop(&mut self) {
    lock(&self.0.state::<Enriching>().lookup).running = None;
  }
}

struct FreshTurn(AppHandle);

impl Drop for FreshTurn {
  fn drop(&mut self) {
    lock(&self.0.state::<Enriching>().fresh).busy = false;
  }
}

/// At startup: a switch that goes off reaches what is under way.
pub fn setup(app: &AppHandle) {
  switches::watch(app, |app| {
    let state = app.state::<Enriching>();
    let now = state.permits.changed(|| switches::now(app));
    if !now.on || !now.new_downloads {
      state.cancel_fresh.store(true, Ordering::SeqCst);
      lock(&state.fresh).found.clear();
    }
  });
}

/// Sends an event, at most one per [`EVERY`] and always when `last` says so.
fn throttled<'a, T: Serialize + Clone>(app: &'a AppHandle, event: &'static str) -> impl Fn(T, bool) + Sync + 'a {
  let sent: Mutex<Option<Instant>> = Mutex::new(None);
  move |payload, always| {
    let mut sent = lock(&sent);
    if !always && sent.is_some_and(|t| t.elapsed() < EVERY) {
      return;
    }
    *sent = Some(Instant::now());
    drop(sent);
    let _ = app.emit(event, payload);
  }
}

#[derive(Clone, Serialize)]
struct Done {
  done: usize,
  total: usize,
}

fn key_of(dir: &str) -> String {
  root_key(&clean_root(dir))
}

fn is_test_library(core: &Core) -> bool {
  core.lib.root.join(MARKER).is_file()
}

/// Where it is kept that a lookup's results are waiting: beside the library's index, in the app's own data
/// folder. Only what was asked for is in it.
fn pending_file(core: &Core) -> PathBuf {
  let index = core.index_path();
  let name = index
    .file_stem()
    .map(|s| s.to_string_lossy().into_owned())
    .unwrap_or_default();
  index.with_file_name(format!("{}-lookup.json", name))
}

fn write_pending(core: &Core, ask: &Ask) {
  if let Ok(text) = serde_json::to_string(ask) {
    // Losing it costs a lookup that is answered from the cache.
    let _ = std::fs::write(pending_file(core), text);
  }
}

fn read_pending(core: &Core) -> Option<Ask> {
  serde_json::from_str(&std::fs::read_to_string(pending_file(core)).ok()?).ok()
}

fn forget_pending(core: &Core) {
  let _ = std::fs::remove_file(pending_file(core));
}

fn open_cache(app: &AppHandle, core: &Core) -> Result<Cache, String> {
  Cache::open(&app_data_dir(app)?, &core.lib.root).map_err(reason)
}

/// What the sheet and the settings show at once.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EnrichState {
  pub switches: Lookups,
  pub test_library: bool,
  /// How far the lookup over this library is, while one runs.
  pub running: Option<LookupProgress>,
  pub found: Option<FoundView>,
  pub last: Option<ChangeSummary>,
}

#[tauri::command]
pub async fn enrich_state(app: AppHandle, library_dir: String) -> Result<EnrichState, String> {
  let key = key_of(&library_dir);
  with_core(&app, library_dir, move |app, core| {
    let state = app.state::<Enriching>();
    let last = core.last_enrich().map_err(reason)?;
    let lookup = lock(&state.lookup);
    Ok(EnrichState {
      switches: switches::now(app),
      test_library: is_test_library(core),
      running: lookup.running.as_ref().filter(|r| **r == key).map(|_| lookup.progress),
      found: lookup.found.get(&key).map(Found::view),
      last,
    })
  })
  .await
}

/// What [`enrich_look`] answers.
#[derive(Serialize, Clone, Debug)]
pub struct EnrichLook {
  pub total: usize,
  pub lacking: Vec<Lacking>,
  pub genre_texts_held: usize,
  pub left: Vec<NamedCount>,
  /// Results of an earlier lookup that still wait, read from the cache.
  pub found: Option<FoundView>,
  pub stopped: bool,
}

/// Reads what the songs lack, and the results that wait from before a restart. Writes nothing, asks nobody.
#[tauri::command]
pub async fn enrich_look(app: AppHandle, library_dir: String) -> Result<EnrichLook, String> {
  let key = key_of(&library_dir);
  with_core(&app, library_dir, move |app, core| {
    let state = app.state::<Enriching>();
    let mine = state.looks.fetch_add(1, Ordering::SeqCst) + 1;
    let looks = state.looks.clone();
    let send = throttled(app, LOOK_EVENT);
    let looked = core
      .look_at_songs(
        None,
        &|done, total| send(Done { done, total }, done == 0 || done == total),
        &|| looks.load(Ordering::SeqCst) != mine,
      )
      .map_err(reason)?;
    let mut found = None;
    if !looked.stopped {
      let mut lookup = lock(&state.lookup);
      let running = lookup.running.as_ref() == Some(&key);
      if !lookup.found.contains_key(&key) && !running {
        if let (Some(ask), Ok(cache)) = (read_pending(core), open_cache(app, core)) {
          let restored = found::restore(&cache, ask, &looked.songs);
          if restored.songs.is_empty() {
            forget_pending(core);
          } else {
            found = Some(restored.view());
            lookup.found.insert(key, restored);
          }
        }
      }
    }
    let cache = open_cache(app, core).ok();
    Ok(EnrichLook {
      total: looked.songs.len(),
      lacking: found::lacking(&looked.songs, cache.as_ref()),
      genre_texts_held: found::genre_texts_held(&looked.songs),
      left: looked.left,
      found,
      stopped: looked.stopped,
    })
  })
  .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  #[serde(default)]
  years: bool,
  #[serde(default)]
  albums: bool,
  #[serde(default)]
  genres: bool,
  #[serde(default)]
  lyrics: bool,
  #[serde(default)]
  names: bool,
  #[serde(default)]
  recheck: bool,
}

impl StartArgs {
  fn ask(&self) -> Ask {
    Ask {
      years: self.years,
      albums: self.albums,
      lyrics: self.lyrics,
      genres: self.genres,
      names: self.names,
      recheck_years: self.years && self.recheck,
    }
  }
}

/// Starts a lookup over the library and returns; `enrich:progress` and `enrich:ended` say the rest. It goes on
/// when the sheet closes.
#[tauri::command]
pub async fn enrich_start(app: AppHandle, args: StartArgs) -> Result<(), String> {
  let app2 = app.clone();
  tauri::async_runtime::spawn_blocking(move || start(&app2, &args))
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

fn start(app: &AppHandle, args: &StartArgs) -> Result<(), String> {
  let core = app.state::<Cores>().get(app, &args.library_dir)?;
  let ask = args.ask();
  may_look_up(&core, &ask)?;
  let key = key_of(&args.library_dir);
  let state = app.state::<Enriching>();
  take_turn(&state.lookup, &state.cancel, &key, LET_GO)?;
  let turn = Turn(app.clone());
  state.cancel.store(false, Ordering::SeqCst);
  let (allowed, held) = state.permits.begin(|| switches::now(app))?;
  let enricher = live(app, &core, allowed)?;
  // From here on there are results to come back to, also after a restart.
  write_pending(&core, &ask);
  lock(&state.lookup).found.remove(&key);
  let (app, cancel) = (app.clone(), state.cancel.clone());
  std::thread::spawn(move || run_library(app, core, enricher, ask, key, &cancel, (turn, held)));
  Ok(())
}

/// The turn of a library lookup. One of another library, which nobody can see or stop any more, is ended and waited
/// for; its answers stay in the cache.
fn take_turn(lookup: &Mutex<Lookup>, cancel: &AtomicBool, key: &str, patience: Duration) -> Result<(), String> {
  let until = Instant::now() + patience;
  loop {
    let mut now = lock(lookup);
    match &now.running {
      None => {
        now.running = Some(key.to_string());
        now.progress = LookupProgress::default();
        return Ok(());
      }
      Some(other) if other != key && Instant::now() < until => cancel.store(true, Ordering::SeqCst),
      Some(_) => return Err(RUNNING.into()),
    }
    drop(now);
    std::thread::sleep(Duration::from_millis(20));
  }
}

/// Refused before anything could go online: nothing chosen, or a library whose songs are made up.
fn may_look_up(core: &Core, ask: &Ask) -> Result<(), String> {
  if !ask.years && !ask.albums && !ask.genres && !ask.lyrics && !ask.names {
    return Err(NOTHING_ASKED.into());
  }
  if is_test_library(core) {
    return Err(MADE_UP.into());
  }
  Ok(())
}

fn live(app: &AppHandle, core: &Core, allowed: Allowed) -> Result<Enricher, String> {
  let cache = open_cache(app, core)?;
  Enricher::live(allowed, &switches::app_version(app), cache).map_err(reason)
}

/// What the page is told when a lookup over the library ended.
#[derive(Serialize, Clone, Debug)]
struct EndedNote {
  dir: String,
  years: usize,
  albums: usize,
  genres: usize,
  lyrics: usize,
  names: usize,
  stopped: Option<Stop>,
  /// It could not run at all.
  error: Option<String>,
}

fn run_library(
  app: AppHandle,
  core: Arc<Core>,
  enricher: Enricher,
  ask: Ask,
  key: String,
  cancel: &AtomicBool,
  turn: (Turn, Held),
) {
  let send = throttled(&app, PROGRESS_EVENT);
  let on = |p: LookupProgress| {
    lock(&app.state::<Enriching>().lookup).progress = p;
    send(p, p.done == 0 || p.done == p.total);
  };
  let result = found::look_up(&core, &enricher, ask, None, cancel, &on);
  let state = app.state::<Enriching>();
  let mut note = EndedNote {
    dir: core.lib.root.to_string_lossy().into_owned(),
    years: 0,
    albums: 0,
    genres: 0,
    lyrics: 0,
    names: 0,
    stopped: None,
    error: None,
  };
  match result {
    Ok(found) => {
      let at = lock(&state.lookup).progress;
      (note.years, note.albums) = (at.years, at.albums);
      (note.genres, note.lyrics, note.names) = (at.genres, at.lyrics, at.names);
      note.stopped = found.ended.stopped.clone();
      if found.songs.is_empty() {
        forget_pending(&core);
      }
      lock(&state.lookup).found.insert(key, found);
    }
    Err(e) => {
      forget_pending(&core);
      note.error = Some(e);
    }
  }
  // Over before the page hears of it: what it asks next finds the results, and may start another.
  drop(turn);
  let _ = app.emit(ENDED_EVENT, note);
}

/// Stop: the lookup over a library, before its next request. Writes go on.
#[tauri::command]
pub fn enrich_stop(app: AppHandle) {
  app.state::<Enriching>().cancel.store(true, Ordering::SeqCst);
}

/// Stop: the writes, after the song they are at. A lookup goes on.
#[tauri::command]
pub fn enrich_stop_writing(app: AppHandle) {
  app.state::<Enriching>().stop_writing.store(true, Ordering::SeqCst);
}

/// The sheet closed while the songs were looked at.
#[tauri::command]
pub fn enrich_look_stop(app: AppHandle) {
  app.state::<Enriching>().looks.fetch_add(1, Ordering::SeqCst);
}

/// The results are not wanted: forgotten. The engine's cache keeps its answers.
#[tauri::command]
pub async fn enrich_dismiss(app: AppHandle, library_dir: String) -> Result<(), String> {
  let key = key_of(&library_dir);
  with_core(&app, library_dir, move |app, core| {
    forget_pending(core);
    lock(&app.state::<Enriching>().lookup).found.remove(&key);
    Ok(())
  })
  .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  picks: Vec<Pick>,
  /// From the lookups for new downloads, not from the library's.
  #[serde(default)]
  fresh: bool,
  /// The song playing now: its file is left alone ("playing now").
  #[serde(default)]
  playing: Option<String>,
  /// The enrichment this one goes on with, so one Undo takes both back.
  #[serde(default)]
  batch: Option<String>,
  /// From the lookup of one song's lyrics (`enrich_lyrics`): written whatever an undo took back before, as the user
  /// asked for them.
  #[serde(default)]
  one: bool,
}

/// Where the results a write picks from are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
  Library,
  Fresh,
  One,
}

impl ApplyArgs {
  fn source(&self) -> Source {
    match (self.one, self.fresh) {
      (true, _) => Source::One,
      (_, true) => Source::Fresh,
      _ => Source::Library,
    }
  }
}

/// What [`enrich_apply`] answers.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Applied {
  #[serde(flatten)]
  pub report: EnrichReport,
  /// The results that are left.
  pub found: Option<FoundView>,
}

/// Writes what the user ticked, as one change. The page names songs; what is written is the host's own.
#[tauri::command]
pub async fn enrich_apply(app: AppHandle, state: State<'_, Enriching>, args: ApplyArgs) -> Result<Applied, String> {
  let turn = Flag::take(&state.writing, WRITING)?;
  state.stop_writing.store(false, Ordering::SeqCst);
  with_core(&app, args.library_dir.clone(), move |app, core| {
    let _turn = turn;
    let _screen = ScreenOn::new(app);
    write_picks(app, core, &args)
  })
  .await
}

fn write_picks(app: &AppHandle, core: &Core, args: &ApplyArgs) -> Result<Applied, String> {
  let state = app.state::<Enriching>();
  let key = key_of(&args.library_dir);
  let inside = |p: &String| core.rel(&PathBuf::from(p)).ok();
  let opts = EnrichOptions {
    protected: args.playing.iter().filter_map(inside).collect(),
    batch: args.batch.clone(),
  };
  let send = throttled(app, WRITING_EVENT);
  let writing = Writing {
    progress: &|done, total| send(Done { done, total }, done == 0 || done == total),
    stop: &|| state.stop_writing.load(Ordering::SeqCst),
  };
  let cache = open_cache(app, core).ok();
  // Worked on a copy: the lock is not held while files are written.
  let source = args.source();
  let mut songs = match source {
    Source::Fresh => lock(&state.fresh).found.get(&key).cloned().unwrap_or_default(),
    Source::One => lock(&state.one).get(&key).cloned().unwrap_or_default(),
    Source::Library => {
      let lookup = lock(&state.lookup);
      if lookup.running.as_ref() == Some(&key) {
        return Err(RUNNING.into());
      }
      lookup.found.get(&key).map(|f| f.songs.clone()).unwrap_or_default()
    }
  };
  let picks = match source {
    Source::Fresh => still_wanted(core, &args.picks)?,
    _ => args.picks.clone(),
  };
  if source == Source::Fresh && picks.is_empty() {
    keep_fresh(&mut lock(&state.fresh).found, key, Vec::new(), &args.picks);
    return Ok(Applied::default());
  }
  let report = found::apply(core, &mut songs, &picks, cache.as_ref(), &opts, &writing)?;
  emit_change(app, &report.report);
  let mut left = None;
  match source {
    Source::Fresh => {
      songs.retain(|s| picks.iter().any(|p| p.path == s.path()));
      keep_fresh(&mut lock(&state.fresh).found, key, songs, &args.picks);
    }
    Source::One => {
      let mut one = lock(&state.one);
      match songs.is_empty() {
        true => one.remove(&key),
        false => one.insert(key, songs),
      };
    }
    Source::Library => {
      let mut lookup = lock(&state.lookup);
      if songs.is_empty() {
        forget_pending(core);
      }
      if let Some(found) = lookup.found.get_mut(&key) {
        found.songs = songs;
        left = Some(found.view());
      }
    }
  }
  Ok(Applied { report, found: left })
}

/// The picks of new downloads without the songs whose enrichment the user took back meanwhile.
fn still_wanted(core: &Core, picks: &[Pick]) -> Result<Vec<Pick>, String> {
  let back = core.enrichments_taken_back().map_err(reason)?;
  let wanted = |p: &&Pick| !RelPath::new(&p.path).is_ok_and(|r| back.has(&r));
  Ok(picks.iter().filter(wanted).cloned().collect())
}

/// What is left of the picked songs takes the place of what was there; songs found meanwhile stay.
fn keep_fresh(found: &mut HashMap<String, Vec<FoundSong>>, key: String, left: Vec<FoundSong>, picks: &[Pick]) {
  let picked = |s: &FoundSong| picks.iter().any(|p| p.path == s.path());
  let mut now: Vec<FoundSong> = found.remove(&key).unwrap_or_default();
  now.retain(|s| !picked(s));
  now.extend(left.into_iter().filter(picked));
  if !now.is_empty() {
    found.insert(key, now);
  }
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  /// The files a download brought.
  paths: Vec<String>,
}

/// What was found for new downloads.
#[derive(Serialize, Clone, Debug, Default)]
pub struct NewFound {
  /// Songs something sure was found for; nothing is written yet.
  pub songs: Vec<SongView>,
  /// Songs that looked like another artist's and are right as they are (`download_titles` named them `unsure`).
  pub names_right: Vec<String>,
  /// Why the lookup ended early (offline, for instance): nobody is bothered with it.
  pub stopped: Option<Stop>,
}

/// Looks up the files a download brought, when the user wants that, and keeps what is sure. `enrich_apply` with
/// `fresh` writes it. Nothing happens, and nothing is said, while the switch is off, offline, and for the test
/// library.
#[tauri::command]
pub async fn enrich_new(app: AppHandle, args: NewArgs) -> Result<NewFound, String> {
  with_core(&app, args.library_dir.clone(), move |app, core| {
    look_up_new(app, core, &args)
  })
  .await
}

fn look_up_new(app: &AppHandle, core: &Core, args: &NewArgs) -> Result<NewFound, String> {
  let switches = switches::now(app);
  if !switches.on || !switches.new_downloads || is_test_library(core) {
    return Ok(NewFound::default());
  }
  let state = app.state::<Enriching>();
  {
    let mut fresh = lock(&state.fresh);
    if fresh.busy {
      return Err(RUNNING.into());
    }
    fresh.busy = true;
  }
  let _turn = FreshTurn(app.clone());
  state.cancel_fresh.store(false, Ordering::SeqCst);
  let Ok((allowed, _held)) = state.permits.begin(|| switches::now(app)) else {
    return Ok(NewFound::default()); // every service is off
  };
  let enricher = live(app, core, allowed)?;
  let found = look_up_files(core, &enricher, &args.paths, &state.cancel_fresh)?;
  let songs = found.songs;
  let view = songs.iter().map(FoundSong::view).collect();
  let mut fresh = lock(&state.fresh);
  let kept = fresh.found.entry(key_of(&args.library_dir)).or_default();
  kept.retain(|old| !songs.iter().any(|s| s.path() == old.path()));
  kept.extend(songs);
  Ok(NewFound {
    songs: view,
    names_right: found.names_right,
    stopped: found.ended.stopped,
  })
}

/// The sure results for these files of the library; others are ignored, and so are songs whose enrichment the user
/// took back before.
fn look_up_files(core: &Core, enricher: &Enricher, paths: &[String], cancel: &AtomicBool) -> Result<Found, String> {
  let back = core.enrichments_taken_back().map_err(reason)?;
  let files: Vec<RelPath> = paths
    .iter()
    .filter_map(|p| core.rel(Path::new(p)).ok())
    .filter(|r| !r.is_app_owned() && soundhood_core::fs::is_audio_file(r.file_name()) && !back.has(r))
    .collect();
  let mut found = found::look_up(core, enricher, Ask::missing(), Some(&files), cancel, &|_| {})?;
  found.songs = found.songs.into_iter().filter_map(FoundSong::only_sure).collect();
  // Switched off meanwhile: nothing of it is used, whatever was found before.
  if cancel.load(Ordering::SeqCst) {
    found.songs.clear();
    found.names_right.clear();
    found.ended.stopped = Some(Stop {
      code: StopCode::SwitchedOff,
      text: String::new(),
    });
  }
  Ok(found)
}
