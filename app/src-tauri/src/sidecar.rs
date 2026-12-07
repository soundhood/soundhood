//! Which yt-dlp, deno and ffmpeg executables the desktop download runs (desktop only).
//!
//! Order, per tool: a verified copy in `<app data>/sidecars/` (the sidecar manager renames a file
//! into that folder only after its checksum verified), then the bundled copy: next to the app's
//! executable in a release build (Tauri strips the target triple), `src-tauri/bin` in a debug build
//! (the `<tool>-<target triple>` files `externalBin` names, or the copy tauri-build put next to the
//! debug executable).
//!
//! ffmpeg is taken from those folders only where ffprobe sits beside it under the same naming:
//! yt-dlp looks for ffprobe next to the ffmpeg it is given, and asks it for the codec of every
//! download. Without such a pair the download falls back to `PATH`, as before: both there, or, where
//! Soundhood has no build to get, ffmpeg alone (yt-dlp then asks ffmpeg itself; `ffmpeg.rs`).
//! The pair in `<app data>/sidecars/` is the one "Get ffmpeg" fetched (`ffmpeg.rs`).
//!
//! Migration rule (build brief 5.10), Phase 0: nothing changes for an existing install. Until the
//! sidecar manager has fetched and verified its own copies, the yt-dlp and deno bundled with the
//! installed app keep being used exactly as before, and `<app config>/cookies.txt` keeps being
//! passed when it exists (see `download.rs`).

use crate::paths::tilde;
use serde::Serialize;
use soundhood_core::sidecars::host_triple;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Folder under the app data dir that holds the sidecar manager's verified copies.
pub const MANAGED_DIR: &str = "sidecars";

/// Where a resolved executable came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
  /// Fetched and checksum-verified by the sidecar manager.
  Verified,
  /// Shipped with (or, in a debug build, vendored for) this build.
  Bundled,
}

/// One executable the download will run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
  pub path: PathBuf,
  pub origin: Origin,
}

/// The executables for one download.
#[derive(Clone, Debug)]
pub struct Sidecars {
  pub ytdlp: Resolved,
  pub deno: Resolved,
  /// `None`: yt-dlp finds ffmpeg on PATH, as before.
  pub ffmpeg: Option<Resolved>,
}

/// Where the ffmpeg a download would use comes from (`ffmpeg_state`, Settings, YouTube).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FfmpegSource {
  /// Fetched and verified by the sidecar manager, in `<app data>/sidecars/`.
  Fetched,
  /// Shipped with this build.
  Bundled,
  /// ffmpeg and ffprobe both on `PATH`: yt-dlp finds them there.
  Path,
  /// ffmpeg on `PATH`, ffprobe not: yt-dlp makes do, asking ffmpeg itself for the codec. Get
  /// ffmpeg brings both where Soundhood has a build to get.
  Alone,
  /// No ffmpeg: a download from a link cannot make a song file.
  Missing,
}

/// Where ffmpeg comes from: the pair `resolve_ffmpeg` found, else what `path_var` (the value of
/// `PATH`) holds, else nowhere.
pub fn ffmpeg_source(found: Option<&Resolved>, path_var: Option<&OsStr>) -> FfmpegSource {
  match found.map(|r| r.origin) {
    Some(Origin::Verified) => FfmpegSource::Fetched,
    Some(Origin::Bundled) => FfmpegSource::Bundled,
    None => match (on_path("ffmpeg", path_var), on_path("ffprobe", path_var)) {
      (Some(_), Some(_)) => FfmpegSource::Path,
      (Some(_), None) => FfmpegSource::Alone,
      (None, _) => FfmpegSource::Missing,
    },
  }
}

/// The program `stem` in a folder of `path_var` (the value of `PATH`), the first one, as a shell
/// would find it.
pub fn on_path(stem: &str, path_var: Option<&OsStr>) -> Option<PathBuf> {
  let name = format!("{stem}{}", std::env::consts::EXE_SUFFIX);
  std::env::split_paths(path_var?)
    .filter(|dir| dir.is_absolute())
    .map(|dir| dir.join(&name))
    .find(|path| usable(path))
}

/// File names `stem` may carry: plain (`yt-dlp.exe`, as installed) and with the target triple
/// (`yt-dlp-x86_64-pc-windows-msvc.exe`, as `externalBin` and `soundhood-tools fetch-sidecars`
/// name them).
fn names(stem: &str) -> Vec<String> {
  let ext = std::env::consts::EXE_SUFFIX;
  let mut out = vec![format!("{stem}{ext}")];
  if let Some(triple) = host_triple() {
    out.push(format!("{stem}-{triple}{ext}"));
  }
  out
}

/// A non-empty regular file. Empty files are CI build-health placeholders, never a real executable.
fn usable(path: &Path) -> bool {
  std::fs::metadata(path)
    .map(|m| m.is_file() && m.len() > 0)
    .unwrap_or(false)
}

/// The first usable file named like `stem` in `dirs`, in order.
fn find(dirs: &[(PathBuf, Origin)], stem: &str) -> Option<Resolved> {
  let names = names(stem);
  for (dir, origin) in dirs {
    for name in &names {
      let path = dir.join(name);
      if usable(&path) {
        return Some(Resolved { path, origin: *origin });
      }
    }
  }
  None
}

/// The first ffmpeg in `dirs` with its ffprobe beside it, named alike (`ffmpeg.exe` and
/// `ffprobe.exe`, or both with the target triple): yt-dlp finds the one from the other that way.
fn find_ffmpeg(dirs: &[(PathBuf, Origin)]) -> Option<Resolved> {
  for (dir, origin) in dirs {
    for (ffmpeg, ffprobe) in names("ffmpeg").into_iter().zip(names("ffprobe")) {
      let path = dir.join(ffmpeg);
      if usable(&path) && usable(&dir.join(ffprobe)) {
        return Some(Resolved { path, origin: *origin });
      }
    }
  }
  None
}

/// The folders searched, in order. `app_data_dir` is `None` only when Tauri cannot name it.
pub fn search_dirs(app_data_dir: Option<&Path>) -> Result<Vec<(PathBuf, Origin)>, String> {
  let mut dirs = Vec::new();
  if let Some(data) = app_data_dir {
    dirs.push((data.join(MANAGED_DIR), Origin::Verified));
  }
  if cfg!(debug_assertions) {
    // Dev: the vendored binaries live in src-tauri/bin (with target-triple names).
    dirs.push((PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("bin"), Origin::Bundled));
  }
  // Release / installed app: Tauri places sidecars NEXT TO the executable, triple stripped.
  let exe = std::env::current_exe().map_err(|e| format!("Cannot locate the app executable: {e}"))?;
  let exe_dir = exe
    .parent()
    .ok_or_else(|| "App executable has no parent folder".to_string())?;
  dirs.push((exe_dir.to_path_buf(), Origin::Bundled));
  Ok(dirs)
}

/// Resolves yt-dlp and deno (both required) and ffmpeg (optional). `home` only shortens the
/// folders named in the error to `~`.
pub fn resolve(app_data_dir: Option<&Path>, home: Option<&Path>) -> Result<Sidecars, String> {
  let dirs = search_dirs(app_data_dir)?;
  resolve_in(&dirs, home)
}

/// The ffmpeg a download would hand to yt-dlp, if one is fetched or bundled (`None`: `PATH`).
pub fn resolve_ffmpeg(app_data_dir: Option<&Path>) -> Result<Option<Resolved>, String> {
  Ok(find_ffmpeg(&search_dirs(app_data_dir)?))
}

fn resolve_in(dirs: &[(PathBuf, Origin)], home: Option<&Path>) -> Result<Sidecars, String> {
  let missing = |tool: &str| {
    let looked: Vec<String> = dirs.iter().map(|(d, _)| tilde(d, home)).collect();
    format!("Could not find {tool} in: {}", looked.join(", "))
  };
  Ok(Sidecars {
    ytdlp: find(dirs, "yt-dlp").ok_or_else(|| missing("yt-dlp"))?,
    deno: find(dirs, "deno").ok_or_else(|| missing("deno"))?,
    ffmpeg: find_ffmpeg(dirs),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn touch(dir: &Path, name: &str, bytes: &[u8]) {
    std::fs::create_dir_all(dir).expect("create test dir");
    std::fs::write(dir.join(name), bytes).expect("write test file");
  }

  fn exe(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
  }

  #[test]
  fn verified_copy_wins_over_the_bundled_one() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let managed = tmp.path().join("data").join(MANAGED_DIR);
    let bundled = tmp.path().join("exe");
    touch(&managed, &exe("yt-dlp"), b"new");
    touch(&bundled, &exe("yt-dlp"), b"old");
    touch(&bundled, &exe("deno"), b"old");
    let dirs = vec![(managed.clone(), Origin::Verified), (bundled.clone(), Origin::Bundled)];
    let s = resolve_in(&dirs, None).expect("resolves");
    assert_eq!(
      s.ytdlp,
      Resolved {
        path: managed.join(exe("yt-dlp")),
        origin: Origin::Verified
      }
    );
    assert_eq!(
      s.deno,
      Resolved {
        path: bundled.join(exe("deno")),
        origin: Origin::Bundled
      }
    );
    assert!(s.ffmpeg.is_none());
  }

  #[test]
  fn triple_named_dev_files_and_empty_placeholders() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = tmp.path().join("bin");
    let Some(triple) = host_triple() else { return };
    let ext = std::env::consts::EXE_SUFFIX;
    touch(&bin, &format!("yt-dlp-{triple}{ext}"), b"x");
    // A CI placeholder is never run.
    touch(&bin, &format!("deno-{triple}{ext}"), b"");
    let dirs = vec![(bin.clone(), Origin::Bundled)];
    let err = resolve_in(&dirs, Some(tmp.path())).expect_err("deno is only a placeholder");
    // The folders it names are home-relative, never the user-profile path itself.
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(err, format!("Could not find deno in: ~{sep}bin"));
    touch(&bin, &format!("deno-{triple}{ext}"), b"x");
    let s = resolve_in(&dirs, None).expect("resolves");
    assert_eq!(s.ytdlp.path, bin.join(format!("yt-dlp-{triple}{ext}")));
  }

  fn path_of(dirs: &[&Path]) -> std::ffi::OsString {
    std::env::join_paths(dirs).expect("join PATH")
  }

  #[test]
  fn ffmpeg_counts_only_with_its_ffprobe_beside_it() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let managed = tmp.path().join("data").join(MANAGED_DIR);
    let bundled = tmp.path().join("exe");
    let dirs = vec![(managed.clone(), Origin::Verified), (bundled.clone(), Origin::Bundled)];
    // ffmpeg alone, or with an empty ffprobe, is no ffmpeg yt-dlp can use.
    touch(&managed, &exe("ffmpeg"), b"x");
    assert_eq!(find_ffmpeg(&dirs), None);
    touch(&managed, &exe("ffprobe"), b"");
    assert_eq!(find_ffmpeg(&dirs), None);
    // A pair further down the list is found then.
    touch(&bundled, &exe("ffmpeg"), b"x");
    touch(&bundled, &exe("ffprobe"), b"x");
    assert_eq!(
      find_ffmpeg(&dirs),
      Some(Resolved {
        path: bundled.join(exe("ffmpeg")),
        origin: Origin::Bundled
      })
    );
    // The fetched pair wins once it is whole.
    touch(&managed, &exe("ffprobe"), b"x");
    assert_eq!(
      find_ffmpeg(&dirs),
      Some(Resolved {
        path: managed.join(exe("ffmpeg")),
        origin: Origin::Verified
      })
    );
    // Named with the target triple, both of them, as `externalBin` names a bundled pair.
    let Some(triple) = host_triple() else { return };
    let ext = std::env::consts::EXE_SUFFIX;
    let bin = tmp.path().join("bin");
    touch(&bin, &format!("ffmpeg-{triple}{ext}"), b"x");
    touch(&bin, &exe("ffprobe"), b"x");
    let dev = vec![(bin.clone(), Origin::Bundled)];
    assert_eq!(find_ffmpeg(&dev), None, "a pair is named alike");
    touch(&bin, &format!("ffprobe-{triple}{ext}"), b"x");
    assert_eq!(
      find_ffmpeg(&dev).map(|r| r.path),
      Some(bin.join(format!("ffmpeg-{triple}{ext}")))
    );
  }

  #[test]
  fn where_ffmpeg_comes_from() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let one = tmp.path().join("one");
    let two = tmp.path().join("two");
    std::fs::create_dir_all(&one).expect("dir");
    std::fs::create_dir_all(&two).expect("dir");
    let fetched = Resolved {
      path: tmp.path().join(exe("ffmpeg")),
      origin: Origin::Verified,
    };
    let bundled = Resolved {
      origin: Origin::Bundled,
      ..fetched.clone()
    };
    let path = path_of(&[&one, &two]);
    // Nothing anywhere.
    assert_eq!(ffmpeg_source(None, Some(&path)), FfmpegSource::Missing);
    assert_eq!(ffmpeg_source(None, None), FfmpegSource::Missing);
    // ffprobe on PATH without ffmpeg: no song file can be made.
    touch(&two, &exe("ffprobe"), b"x");
    assert_eq!(ffmpeg_source(None, Some(&path)), FfmpegSource::Missing);
    std::fs::remove_file(two.join(exe("ffprobe"))).expect("remove");
    // ffmpeg on PATH without ffprobe: alone, which yt-dlp makes do with.
    touch(&one, &exe("ffmpeg"), b"x");
    assert_eq!(ffmpeg_source(None, Some(&path)), FfmpegSource::Alone);
    // Both on PATH, in different folders: found, nothing to fetch.
    touch(&two, &exe("ffprobe"), b"x");
    assert_eq!(ffmpeg_source(None, Some(&path)), FfmpegSource::Path);
    assert_eq!(on_path("ffprobe", Some(&path)), Some(two.join(exe("ffprobe"))));
    // A fetched or bundled pair is what the download uses, whatever PATH holds.
    assert_eq!(ffmpeg_source(Some(&fetched), Some(&path)), FfmpegSource::Fetched);
    assert_eq!(ffmpeg_source(Some(&bundled), None), FfmpegSource::Bundled);
    // An empty placeholder on PATH, and a relative PATH entry, count for nothing.
    touch(&two, &exe("ffmpeg"), b"");
    let rel = path_of(&[Path::new("two"), &two]);
    assert_eq!(on_path("ffmpeg", Some(&rel)), None);
  }

  #[test]
  fn ffmpeg_states_reach_the_page_in_its_words() {
    let words: Vec<String> = [
      FfmpegSource::Fetched,
      FfmpegSource::Bundled,
      FfmpegSource::Path,
      FfmpegSource::Alone,
      FfmpegSource::Missing,
    ]
    .iter()
    .map(|s| serde_json::to_string(s).expect("json"))
    .collect();
    assert_eq!(
      words,
      ["\"fetched\"", "\"bundled\"", "\"path\"", "\"alone\"", "\"missing\""]
    );
  }
}
