//! A download's own songs get the title and artist they are certain to have, on the PC and on the phone alike: the
//! page calls this when the download is done, before its songs are listed, filed into playlists or looked up. The
//! rules and the write are the core's (`Core::correct_new_titles`). Part of downloading: no setting, no network.
//! A song that may be by somebody else than its uploader is only named (`unsure`): the page says so, and "Clean up and
//! enrich new downloads" asks who is right (`enrich`).

use crate::state::{emit_change, reason, with_core};
use serde::Deserialize;
use soundhood_core::api::Core;
use soundhood_core::ingest::{BatchReport, NewTitles};
use soundhood_core::RelPath;
use std::path::PathBuf;
use tauri::AppHandle;

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadTitlesArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  /// The files the download brought (`ytdlp:files`, or the phone's result).
  paths: Vec<String>,
}

/// What was changed, and what the user or a lookup has to say; most downloads need nothing.
#[tauri::command]
pub async fn download_titles(app: AppHandle, args: DownloadTitlesArgs) -> Result<NewTitles, String> {
  with_core(&app, args.library_dir, move |app, core| {
    new_titles(core, &args.paths, |r| emit_change(app, r))
  })
  .await
}

/// `download_titles`: only files inside the library.
fn new_titles(core: &Core, paths: &[String], emit: impl FnOnce(&BatchReport)) -> Result<NewTitles, String> {
  let files: Vec<RelPath> = paths.iter().filter_map(|p| core.rel(&PathBuf::from(p)).ok()).collect();
  let out = core.correct_new_titles(&files).map_err(reason)?;
  emit(&out.report);
  Ok(out)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::state::changed;
  use soundhood_core::fixtures::{generate, FixtureSpec};
  use std::cell::Cell;

  #[test]
  fn a_downloads_video_title_is_one_change_the_ui_is_told_about() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let spec = FixtureSpec {
      tracks: 24,
      ..FixtureSpec::default()
    };
    generate(&root, &spec).unwrap();
    let (core, _) = Core::open(&root, &tmp.path().join("data"), None).unwrap();
    let songs = core.scan().unwrap();
    let video = songs
      .iter()
      .find(|t| t.title.contains("(Official"))
      .expect("a video's title");
    let other = songs.iter().find(|t| t.path != video.path).unwrap();
    let sent = Cell::new(None);
    let run = |paths: &[String]| {
      sent.set(None);
      new_titles(&core, paths, |r| sent.set(Some(changed(r)))).unwrap()
    };
    let outside = tmp.path().join("elsewhere.m4a").to_string_lossy().into_owned();
    let none = run(&[other.path.clone(), outside, String::new()]);
    assert_eq!((none.titles.len(), sent.get()), (0, Some(false)));
    let got = run(std::slice::from_ref(&video.path));
    assert_eq!((got.titles.len(), sent.get()), (1, Some(true)));
    let now = core.tracks().unwrap();
    let shown = now.iter().find(|t| t.path == video.path).unwrap();
    assert_eq!(shown.title, got.titles[0].title);
    assert_eq!(core.last_change().unwrap().unwrap().batch, got.report.batch);
    core.undo_batch(&got.report.batch).unwrap();
    assert_eq!(core.scan().unwrap(), songs);
  }
}
