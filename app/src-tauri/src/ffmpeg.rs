//! ffmpeg on the PC (Settings, YouTube, and the notice of a download that needs it): where the ffmpeg
//! a download would use comes from, and "Get ffmpeg", which has the sidecar manager fetch the pinned
//! LGPL build from FFmpeg-Builds on GitHub into `<app data>/sidecars/`, where `sidecar.rs` finds it.
//! Only when the user presses it: never at start, never by itself, and not while ffmpeg and ffprobe
//! are both on `PATH` or ship with the app. One fetch at a time, with progress events and Stop.
//! The phone carries its own ffmpeg inside youtubedl-android: these commands refuse there.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, State};

// The phone's build has the shapes and Stop only; what the PC alone uses is no dead code there.

/// How far a fetch is: `{stage: "download" | "unpack", done, total}`, in bytes (`total` 0 while the
/// server has not said).
#[cfg_attr(mobile, allow(dead_code))]
pub const PROGRESS_EVENT: &str = "ffmpeg:progress";

/// What a download started without ffmpeg is refused with, before yt-dlp runs, where Soundhood can
/// get it. The page knows both refusals by their first words, "ffmpeg is needed first:", and says
/// why in a notice instead of an error (offering Get ffmpeg here); the log keeps the line.
#[cfg_attr(mobile, allow(dead_code))]
pub const NEEDED: &str = "ffmpeg is needed first: Get ffmpeg in Settings, YouTube.";

/// The same where Soundhood has no build to get (macOS, Linux on ARM): there is no Get ffmpeg there.
#[cfg_attr(mobile, allow(dead_code))]
pub const NEEDED_ON_PATH: &str = "ffmpeg is needed first: install ffmpeg and ffprobe so that they are on PATH.";

/// The log line of a download that goes with ffmpeg alone on `PATH`, where there is no build to get.
#[cfg_attr(mobile, allow(dead_code))]
const ALONE: &str = "[soundhood] ffmpeg is on PATH, ffprobe is not: yt-dlp makes do with ffmpeg alone";

/// What a fetch the user stopped says.
#[cfg_attr(mobile, allow(dead_code))]
const STOPPED: &str = "Stopped. Nothing was installed.";

/// Tauri-managed: whether a fetch is going, and whether it was asked to stop.
#[derive(Default)]
pub struct Fetching {
  busy: Arc<AtomicBool>,
  stop: Arc<AtomicBool>,
}

/// Held while a fetch goes; the next one may start when it is dropped.
#[cfg_attr(mobile, allow(dead_code))]
struct Turn {
  busy: Arc<AtomicBool>,
  stop: Arc<AtomicBool>,
}

#[cfg_attr(mobile, allow(dead_code))]
impl Fetching {
  fn begin(&self) -> Result<Turn, String> {
    if self.busy.swap(true, Ordering::SeqCst) {
      return Err("ffmpeg is being fetched already".into());
    }
    self.stop.store(false, Ordering::SeqCst);
    Ok(Turn {
      busy: self.busy.clone(),
      stop: self.stop.clone(),
    })
  }

  fn going(&self) -> bool {
    self.busy.load(Ordering::SeqCst)
  }
}

impl Drop for Turn {
  fn drop(&mut self) {
    self.busy.store(false, Ordering::SeqCst);
  }
}

/// The answer of `ffmpeg_state`.
#[cfg_attr(mobile, allow(dead_code))]
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegState {
  /// "fetched" | "bundled" | "path" | "missing" (`sidecar::FfmpegSource`).
  pub source: String,
  /// Soundhood can get ffmpeg on this PC: a build is pinned for it.
  pub can_fetch: bool,
  /// The size of that download in bytes, 0 when there is none.
  pub bytes: u64,
  /// The FFmpeg release line it brings ("8.1").
  pub version: String,
  /// A fetch is going now.
  pub fetching: bool,
}

/// The answer of `ffmpeg_fetch`: ffmpeg's state after it, and the sidecar manager's lines for the
/// log (where it came from, the hashes, what was installed; the home folder as `~`).
#[cfg_attr(mobile, allow(dead_code))]
#[derive(Serialize, Clone, Debug)]
pub struct FfmpegFetched {
  pub state: FfmpegState,
  pub log: Vec<String>,
}

/// Stop for the fetch that is going; nothing when none is.
#[tauri::command]
pub fn ffmpeg_fetch_stop(fetching: State<'_, Fetching>) {
  fetching.stop.store(true, Ordering::SeqCst);
}

#[cfg(mobile)]
const PHONE: &str = "The phone carries its own ffmpeg.";

#[cfg(mobile)]
#[tauri::command]
pub async fn ffmpeg_state(_app: AppHandle) -> Result<FfmpegState, String> {
  Err(PHONE.into())
}

#[cfg(mobile)]
#[tauri::command]
pub async fn ffmpeg_fetch(_app: AppHandle, _fetching: State<'_, Fetching>) -> Result<FfmpegFetched, String> {
  Err(PHONE.into())
}

/// Where the ffmpeg a download would use comes from, and whether Soundhood can get it here.
#[cfg(desktop)]
#[tauri::command]
pub async fn ffmpeg_state(app: AppHandle) -> Result<FfmpegState, String> {
  use tauri::Manager;
  let going = app.state::<Fetching>().going();
  let data_dir = crate::state::app_data_dir(&app)?;
  tauri::async_runtime::spawn_blocking(move || desktop::state(&data_dir, going))
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

/// What a download from a link does about ffmpeg, asked before yt-dlp runs and before anything is
/// made on disk (`download.rs`, with `data_dir` the app data folder): go, with a line for the log
/// or none, or be refused with `NEEDED` or `NEEDED_ON_PATH`.
#[cfg(desktop)]
pub fn download_gate(data_dir: Option<&std::path::Path>) -> Result<Option<&'static str>, String> {
  use crate::sidecar::{ffmpeg_source, resolve_ffmpeg};
  use soundhood_core::sidecars::host_triple;
  use soundhood_core::ytdlp::pins;
  let found = resolve_ffmpeg(data_dir)?;
  let source = ffmpeg_source(found.as_ref(), std::env::var_os("PATH").as_deref());
  let can_fetch = host_triple().and_then(pins::ffmpeg).is_some();
  desktop::gate(source, can_fetch).map_err(str::to_string)
}

/// Get ffmpeg (or get it again): fetches and verifies the pinned build, sends `ffmpeg:progress`
/// while it goes, and answers once it is installed, stopped or refused.
#[cfg(desktop)]
#[tauri::command]
pub async fn ffmpeg_fetch(app: AppHandle, fetching: State<'_, Fetching>) -> Result<FfmpegFetched, String> {
  let turn = fetching.begin()?;
  let data_dir = crate::state::app_data_dir(&app)?;
  let home = crate::state::home_dir(&app);
  let stop = turn.stop.clone();
  let worker = app.clone();
  let dir = data_dir.clone();
  let fetched = tauri::async_runtime::spawn_blocking(move || desktop::fetch(&worker, &dir, &stop))
    .await
    .map_err(|e| format!("internal error: {e}"))?;
  let stopped = turn.stop.load(Ordering::SeqCst);
  drop(turn);
  let tilde = |line: &str| crate::paths::tilde_in(line, home.as_deref());
  match fetched {
    Ok(log) => {
      let log: Vec<String> = log.iter().map(|l| tilde(l)).collect();
      for line in &log {
        crate::state::log(line);
      }
      let state = tauri::async_runtime::spawn_blocking(move || desktop::state(&data_dir, false))
        .await
        .map_err(|e| format!("internal error: {e}"))??;
      Ok(FfmpegFetched { state, log })
    }
    Err(_) if stopped => Err(STOPPED.into()),
    Err(e) => Err(tilde(&e)),
  }
}

#[cfg(desktop)]
mod desktop {
  use super::{FfmpegState, ALONE, NEEDED, NEEDED_ON_PATH, PROGRESS_EVENT};
  use crate::sidecar::{ffmpeg_source, resolve_ffmpeg, FfmpegSource, MANAGED_DIR};
  use soundhood_core::sidecars::{fetch_watched, host_triple, Asset, Progress};
  use soundhood_core::ytdlp::pins;
  use std::path::Path;
  use std::sync::atomic::{AtomicBool, Ordering};
  use std::sync::Mutex;
  use std::time::{Duration, Instant};
  use tauri::{AppHandle, Emitter};

  /// The shortest time between two progress events.
  const EVERY: Duration = Duration::from_millis(150);

  /// ffmpeg's state for this PC, with `data_dir` the app data folder.
  pub fn state(data_dir: &Path, going: bool) -> Result<FfmpegState, String> {
    let found = resolve_ffmpeg(Some(data_dir))?;
    let source = ffmpeg_source(found.as_ref(), std::env::var_os("PATH").as_deref());
    Ok(state_of(source, host_triple().and_then(pins::ffmpeg), going))
  }

  /// The state for `source` on a PC whose pinned build is `pin`.
  pub fn state_of(source: FfmpegSource, pin: Option<&pins::PinnedArchive>, going: bool) -> FfmpegState {
    let word = serde_json::to_value(source)
      .ok()
      .and_then(|v| v.as_str().map(str::to_string))
      .unwrap_or_default();
    FfmpegState {
      source: word,
      can_fetch: pin.is_some(),
      bytes: pin.map_or(0, |p| p.bytes),
      version: pins::FFMPEG_VERSION.to_string(),
      fetching: going,
    }
  }

  /// Why there is nothing to fetch for `source`, if there is not.
  pub fn nothing_to_get(source: FfmpegSource) -> Option<&'static str> {
    match source {
      FfmpegSource::Path => Some("ffmpeg and ffprobe are on PATH already; nothing to get"),
      FfmpegSource::Bundled => Some("ffmpeg comes with Soundhood; nothing to get"),
      FfmpegSource::Fetched | FfmpegSource::Alone | FfmpegSource::Missing => None,
    }
  }

  /// What a download does with ffmpeg from `source` on a PC where Soundhood can (`can_fetch`) or
  /// cannot get it. Refused where yt-dlp could make no song file, and where Get ffmpeg would bring
  /// the ffprobe that is missing; with ffmpeg alone on `PATH` and nothing to get, it goes without
  /// ffprobe, as it did before Soundhood looked.
  pub fn gate(source: FfmpegSource, can_fetch: bool) -> Result<Option<&'static str>, &'static str> {
    match source {
      FfmpegSource::Fetched | FfmpegSource::Bundled | FfmpegSource::Path => Ok(None),
      FfmpegSource::Alone | FfmpegSource::Missing if can_fetch => Err(NEEDED),
      FfmpegSource::Alone => Ok(Some(ALONE)),
      FfmpegSource::Missing => Err(NEEDED_ON_PATH),
    }
  }

  /// Fetches the pinned build into `<data_dir>/sidecars/` and returns the sidecar manager's lines.
  pub fn fetch(app: &AppHandle, data_dir: &Path, stop: &AtomicBool) -> Result<Vec<String>, String> {
    let found = resolve_ffmpeg(Some(data_dir))?;
    let source = ffmpeg_source(found.as_ref(), std::env::var_os("PATH").as_deref());
    if let Some(why) = nothing_to_get(source) {
      return Err(why.into());
    }
    let asset = host_triple()
      .and_then(|t| Asset::ffmpeg_pinned(t).ok())
      .ok_or("Soundhood cannot get ffmpeg for this system. Install ffmpeg and ffprobe so that they are on PATH.")?;
    let last: Mutex<Option<Instant>> = Mutex::new(None);
    let progress = |p: Progress| {
      let (done, total) = match p {
        Progress::Download { done, total } | Progress::Unpack { done, total } => (done, total),
      };
      let mut last = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
      if done < total && last.is_some_and(|t| t.elapsed() < EVERY) {
        return;
      }
      *last = Some(Instant::now());
      drop(last);
      let _ = app.emit(PROGRESS_EVENT, p);
    };
    let report = fetch_watched(&asset, &data_dir.join(MANAGED_DIR), None, &progress, &|| {
      stop.load(Ordering::SeqCst)
    })
    .map_err(|e| e.reason())?;
    Ok(report.log)
  }
}

#[cfg(all(test, desktop))]
mod tests {
  use super::desktop::{gate, nothing_to_get, state_of};
  use super::*;
  use crate::sidecar::FfmpegSource;
  use soundhood_core::ytdlp::pins;

  #[test]
  fn one_fetch_at_a_time() {
    let fetching = Fetching::default();
    let turn = fetching.begin().expect("the first one starts");
    assert!(fetching.going());
    assert_eq!(
      fetching.begin().err().as_deref(),
      Some("ffmpeg is being fetched already")
    );
    // Stop from an earlier fetch does not stop the next one.
    turn.stop.store(true, Ordering::SeqCst);
    drop(turn);
    assert!(!fetching.going());
    let next = fetching.begin().expect("the next one starts");
    assert!(!next.stop.load(Ordering::SeqCst));
  }

  #[test]
  fn the_state_the_page_reads() {
    let windows = pins::ffmpeg("x86_64-pc-windows-msvc");
    let state = state_of(FfmpegSource::Missing, windows, false);
    assert_eq!(
      serde_json::to_value(&state).expect("json"),
      serde_json::json!({
        "source": "missing",
        "canFetch": true,
        "bytes": 81_589_449u64,
        "version": "8.1",
        "fetching": false,
      })
    );
    // Where no build is pinned (macOS, Linux on ARM) there is nothing to offer but PATH.
    let elsewhere = state_of(FfmpegSource::Missing, None, false);
    assert!(!elsewhere.can_fetch);
    assert_eq!(elsewhere.bytes, 0);
    assert_eq!(state_of(FfmpegSource::Path, windows, true).source, "path");
    assert!(state_of(FfmpegSource::Fetched, windows, true).fetching);
  }

  #[test]
  fn nothing_is_fetched_while_ffmpeg_is_on_path_or_bundled() {
    assert!(nothing_to_get(FfmpegSource::Path).is_some());
    assert!(nothing_to_get(FfmpegSource::Bundled).is_some());
    // Missing, or ffmpeg alone on PATH: Get ffmpeg. Fetched: Get again, the repair.
    assert!(nothing_to_get(FfmpegSource::Missing).is_none());
    assert!(nothing_to_get(FfmpegSource::Alone).is_none());
    assert!(nothing_to_get(FfmpegSource::Fetched).is_none());
  }

  #[test]
  fn a_download_is_refused_only_where_it_cannot_work_or_get_ffmpeg_helps() {
    for can_fetch in [true, false] {
      assert_eq!(gate(FfmpegSource::Fetched, can_fetch), Ok(None));
      assert_eq!(gate(FfmpegSource::Bundled, can_fetch), Ok(None));
      assert_eq!(gate(FfmpegSource::Path, can_fetch), Ok(None));
    }
    // Where Soundhood can get it (Windows, Linux on x64): Get ffmpeg, also for the missing ffprobe.
    assert_eq!(gate(FfmpegSource::Missing, true), Err(NEEDED));
    assert_eq!(gate(FfmpegSource::Alone, true), Err(NEEDED));
    // Where it cannot (macOS, Linux on ARM): no button to point at; ffmpeg alone goes, as before.
    assert_eq!(gate(FfmpegSource::Missing, false), Err(NEEDED_ON_PATH));
    assert_eq!(gate(FfmpegSource::Alone, false), Ok(Some(ALONE)));
    // The page knows both refusals by their first words.
    for words in [NEEDED, NEEDED_ON_PATH] {
      assert!(words.starts_with("ffmpeg is needed first: "), "{words}");
    }
  }
}
