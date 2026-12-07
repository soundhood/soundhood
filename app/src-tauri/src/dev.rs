//! Developer and support commands: the fixture-library switch, "Run self-test" and diagnostics.
//! Nothing here writes into a user's library.

use crate::paths::tilde;
use crate::state::{app_cache_dir, app_data_dir, home_dir, reason, Cores};
use serde::Serialize;
use soundhood_core::api::{Core, SelfTestReport};
use soundhood_core::fixtures::{generate, FixtureSpec, MARKER, VERSION};
use soundhood_core::Platform;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Folder under the app data dir that holds the generated fixture library, as the first version made it.
const FIRST_FIXTURE_DIR: &str = "fixture-library";

/// The answer of `dev_fixture_root`.
#[derive(Serialize, Clone, Debug)]
pub struct FixtureRoot {
  /// Absolute path of the fixture library, or "" when the switch is off.
  pub root: String,
}

/// "Use fixture root": generates the fixture library under `<app data>/fixture-library-<version>` when it
/// is not there yet and returns its path; `enable: false` returns "". The UI switches its library root
/// to the answer, so screenshots and device tests never show a real library.
#[tauri::command]
pub async fn dev_fixture_root(app: AppHandle, enable: bool) -> Result<FixtureRoot, String> {
  if !enable {
    return Ok(FixtureRoot { root: String::new() });
  }
  let data_dir = app_data_dir(&app)?;
  tauri::async_runtime::spawn_blocking(move || {
    let root = fixture_root(&data_dir)?;
    Ok(FixtureRoot {
      root: root.to_string_lossy().into_owned(),
    })
  })
  .await
  .map_err(|e| format!("internal error: {e}"))?
}

/// The fixture library of this version under `data_dir`, made when it is not there. A folder of its own
/// per version: the index of an older one (with its dates) never meets it, and a file of the old one that
/// is open holds nothing up. The old ones are removed, as far as they can be.
fn fixture_root(data_dir: &Path) -> Result<PathBuf, String> {
  let dir = |v: u32| match v {
    1 => data_dir.join(FIRST_FIXTURE_DIR),
    v => data_dir.join(format!("{FIRST_FIXTURE_DIR}-{v}")),
  };
  let dest = dir(VERSION);
  // The marker is written first by `generate`, so a folder with it is a fixture library, even
  // when the app has since added its own `_Soundhood/` bookkeeping to it.
  if !dest.join(MARKER).is_file() {
    generate(&dest, &FixtureSpec::default()).map_err(reason)?;
  }
  for old in (1..VERSION).map(dir) {
    if old.join(MARKER).is_file() {
      let _ = std::fs::remove_dir_all(old);
    }
  }
  Ok(dest)
}

/// "Run self-test": the bundled fixture checks, run in a scratch folder under the app cache dir.
#[tauri::command]
pub async fn self_test(app: AppHandle) -> Result<SelfTestReport, String> {
  let scratch = app_cache_dir(&app)?;
  tauri::async_runtime::spawn_blocking(move || {
    std::fs::create_dir_all(&scratch).map_err(|e| format!("Cannot create the cache folder: {e}"))?;
    Ok(Core::self_test(&scratch))
  })
  .await
  .map_err(|e| format!("internal error: {e}"))?
}

/// The answer of `diagnostics`. Every path has the user's home folder replaced by `~`.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
  pub app_version: String,
  /// "desktop" | "android".
  pub platform: Platform,
  /// Operating system and CPU, e.g. "windows x86_64".
  pub os: String,
  pub device_id: String,
  /// This device's index for `libraryDir`, or "" when no library was named.
  pub index_path: String,
  /// Orphaned temp files the core removed when it opened `libraryDir` in this session.
  pub orphans_removed: Vec<String>,
  /// The yt-dlp / deno / ffmpeg a download would run, and where each came from.
  pub sidecars: String,
}

/// What support needs to know about this install, safe to paste anywhere: no account name, no
/// absolute user-profile path.
#[tauri::command]
pub async fn diagnostics(app: AppHandle, library_dir: Option<String>) -> Result<Diagnostics, String> {
  let data_dir = app_data_dir(&app)?;
  tauri::async_runtime::spawn_blocking(move || {
    let home = home_dir(&app);
    let device_id = soundhood_core::fs::device_id(&data_dir).map_err(reason)?.0;
    let library_dir = library_dir.filter(|d| !d.trim().is_empty());
    let (index_path, orphans_removed) = match &library_dir {
      Some(dir) => {
        let core = app.state::<Cores>().get(&app, dir)?;
        let orphans = app
          .state::<Cores>()
          .open_report(dir)
          .map(|r| r.orphans_removed)
          .unwrap_or_default();
        let orphans = orphans
          .iter()
          .map(|o| tilde(&PathBuf::from(o), home.as_deref()))
          .collect();
        (tilde(&core.index_path(), home.as_deref()), orphans)
      }
      None => (String::new(), Vec::new()),
    };
    Ok(Diagnostics {
      app_version: app.package_info().version.to_string(),
      platform: Platform::current(),
      os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
      device_id,
      index_path,
      orphans_removed,
      sidecars: sidecars_in_use(&data_dir, home.as_deref()),
    })
  })
  .await
  .map_err(|e| format!("internal error: {e}"))?
}

#[cfg(desktop)]
fn sidecars_in_use(data_dir: &std::path::Path, home: Option<&std::path::Path>) -> String {
  use crate::sidecar::{ffmpeg_source, resolve, FfmpegSource, Origin, Resolved};
  let describe = |name: &str, r: &Resolved| {
    let origin = match r.origin {
      Origin::Verified => "verified copy",
      Origin::Bundled => "bundled",
    };
    format!("{name}: {} ({origin})", tilde(&r.path, home))
  };
  match resolve(Some(data_dir), home) {
    Ok(s) => {
      let ffmpeg = match &s.ffmpeg {
        Some(f) => describe("ffmpeg", f),
        None => match ffmpeg_source(None, std::env::var_os("PATH").as_deref()) {
          FfmpegSource::Path => "ffmpeg: from PATH".to_string(),
          FfmpegSource::Alone => "ffmpeg: from PATH, without ffprobe".to_string(),
          _ => "ffmpeg: missing (not on PATH)".to_string(),
        },
      };
      [describe("yt-dlp", &s.ytdlp), describe("deno", &s.deno), ffmpeg].join("; ")
    }
    Err(e) => e,
  }
}

#[cfg(mobile)]
fn sidecars_in_use(_data_dir: &std::path::Path, _home: Option<&std::path::Path>) -> String {
  "none: the phone downloads through the soundhood-ytdl plugin (youtubedl-android)".to_string()
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The plugin refuses to sync a library holding this marker; it keeps its own copy of the name
  /// because it does not depend on the core.
  #[test]
  fn the_plugin_knows_the_fixture_marker() {
    assert_eq!(tauri_plugin_soundhood_ytdl::FIXTURE_MARKER, MARKER);
  }

  #[test]
  fn a_test_library_of_an_older_version_is_made_again() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join(FIRST_FIXTURE_DIR);
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(MARKER), b"").unwrap();
    std::fs::write(old.join("a.mp3"), b"").unwrap();
    let root = fixture_root(tmp.path()).unwrap();
    assert!(root.join(MARKER).is_file() && root.join("_Playlists").is_dir());
    assert!(!old.exists());
    // It stays as the owner left it, also when he changed something in it.
    let mine = root.join("mine.txt");
    std::fs::write(&mine, b"x").unwrap();
    assert_eq!(fixture_root(tmp.path()).unwrap(), root);
    assert!(mine.is_file());
    // A folder of that name that the app did not make is not touched.
    std::fs::create_dir_all(&old).unwrap();
    fixture_root(tmp.path()).unwrap();
    assert!(old.is_dir());
  }
}
