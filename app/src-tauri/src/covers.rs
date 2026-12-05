//! Playlist covers: handing one over to the page, and the two writes (a picture, the default mix again). Which
//! picture a playlist has is in the list of playlists (`PlaylistFile.cover`); the core does the rest.

use crate::files::off_main;
use crate::paths::clean_root;
use crate::state::{emit_change, reason, with_core};
use serde::Deserialize;
use soundhood_core::api::Core;
use soundhood_core::ingest::{BatchReport, NewCover};
use soundhood_core::playlist::covers;
use soundhood_core::{base64, PlaylistFile};
use tauri::AppHandle;

/// The picture a playlist's `cover` names, raw bytes (JPEG); an error when it cannot be read (the page then shows
/// the mix).
#[tauri::command]
pub async fn playlist_cover(library_dir: String, cover: String) -> Result<tauri::ipc::Response, String> {
  off_main(move || {
    let bytes = covers::picture(&clean_root(&library_dir), &cover).map_err(|e| e.reason())?;
    Ok(tauri::ipc::Response::new(bytes))
  })
  .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoverArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  name: String,
  /// The picture, base64: Android's web view cannot send a command raw bytes. Not for the mix.
  #[serde(default)]
  jpeg: String,
}

/// Gives a playlist a picture.
#[tauri::command]
pub async fn playlist_cover_set(app: AppHandle, args: CoverArgs) -> Result<PlaylistFile, String> {
  with_core(&app, args.library_dir.clone(), move |app, core| {
    set_cover(core, &args, |r| emit_change(app, r))
  })
  .await
}

/// `playlist_cover_set`: the picture the playlist has already is success, and nothing is written.
pub(crate) fn set_cover(
  core: &Core,
  args: &CoverArgs,
  emit: impl FnOnce(&BatchReport),
) -> Result<PlaylistFile, String> {
  let bytes = picture_of(&args.jpeg)?;
  let (playlist, report) = core
    .playlist_cover_set(&args.name, NewCover::Picture(bytes))
    .map_err(reason)?;
  emit(&report);
  Ok(playlist)
}

fn picture_of(text: &str) -> Result<Vec<u8>, String> {
  // Base64 is a third longer: never a huge text turned into bytes first.
  if text.len() > covers::MAX_BYTES / 3 * 4 + 8 {
    return Err("the picture is larger than 2 MB".into());
  }
  base64::decode(text).ok_or_else(|| "the picture did not arrive whole".into())
}

/// Gives a playlist the default mix again.
#[tauri::command]
pub async fn playlist_cover_mix(app: AppHandle, args: CoverArgs) -> Result<PlaylistFile, String> {
  with_core(&app, args.library_dir.clone(), move |app, core| {
    set_mix(core, &args, |r| emit_change(app, r))
  })
  .await
}

/// `playlist_cover_mix`: a playlist that has the mix already is success, and nothing is written.
pub(crate) fn set_mix(core: &Core, args: &CoverArgs, emit: impl FnOnce(&BatchReport)) -> Result<PlaylistFile, String> {
  let (playlist, report) = core.playlist_cover_set(&args.name, NewCover::Mix).map_err(reason)?;
  emit(&report);
  Ok(playlist)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::library::{undo_change, NO_RECORD};
  use crate::state::changed;
  use soundhood_core::fixtures::{generate, FixtureSpec};
  use std::cell::RefCell;
  use tauri::async_runtime::block_on;

  /// The smallest picture the core takes: a start, a frame of 64 x 64 and an end; `note` makes another one of it.
  fn jpeg(note: u8) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8, 0xff, 0xfe, 0x00, 0x03, note];
    out.extend([0xff, 0xc0, 0x00, 0x0b, 8, 0, 64, 0, 64, 1, 1, 0x11, 0, 0xff, 0xd9]);
    out
  }

  fn base64_of(bytes: &[u8]) -> String {
    base64::encode(bytes)
  }

  fn library() -> (tempfile::TempDir, Core) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let spec = FixtureSpec {
      tracks: 6,
      folders: 2,
      playlists: 2,
      messy: false,
    };
    generate(&root, &spec).unwrap();
    let (core, _) = Core::open(&root, &tmp.path().join("data"), None).unwrap();
    core.scan().unwrap();
    (tmp, core)
  }

  fn args(core: &Core, name: &str, jpeg: String) -> CoverArgs {
    CoverArgs {
      library_dir: core.lib.root.to_string_lossy().into_owned(),
      name: name.into(),
      jpeg,
    }
  }

  fn listed(core: &Core, name: &str) -> Option<String> {
    core
      .playlists()
      .unwrap()
      .into_iter()
      .find(|p| p.name == name)
      .unwrap()
      .cover
  }

  fn bytes_of(core: &Core, cover: &str) -> Result<Vec<u8>, String> {
    let dir = format!("{}/", core.lib.root.display());
    let answer = block_on(playlist_cover(dir, cover.to_string()))?;
    match tauri::ipc::IpcResponse::body(answer).unwrap() {
      tauri::ipc::InvokeResponseBody::Raw(bytes) => Ok(bytes),
      _ => panic!("raw bytes"),
    }
  }

  #[test]
  fn a_picture_is_set_listed_handed_over_and_undone() {
    let (_tmp, core) = library();
    let sent = RefCell::new(Vec::new());
    let emit = |r: &BatchReport| sent.borrow_mut().push((r.batch.clone(), changed(r)));
    let pl = set_cover(&core, &args(&core, "Favourites", base64_of(&jpeg(1))), emit).unwrap();
    let cover = pl.cover.clone().expect("a cover");
    assert_eq!(listed(&core, "Favourites"), Some(cover.clone()));
    assert_eq!(listed(&core, "Focus"), None);
    assert_eq!(bytes_of(&core, &cover), Ok(jpeg(1)));

    // The same again and a mix that is there already: success, and no change for the page.
    set_cover(&core, &args(&core, "Favourites", base64_of(&jpeg(1))), emit).unwrap();
    set_mix(&core, &args(&core, "Focus", String::new()), emit).unwrap();
    let pl = set_mix(&core, &args(&core, "Favourites", String::new()), emit).unwrap();
    assert_eq!((pl.cover, listed(&core, "Favourites")), (None, None));
    let sent = sent.into_inner();
    assert_eq!(sent.iter().map(|s| s.1).collect::<Vec<_>>(), [true, false, false, true]);

    let undo = |batch: &str| undo_change(&core, batch, &|_, _| {}, |_| {});
    assert_eq!(undo(&sent[3].0).unwrap().applied.len(), 1);
    assert_eq!(bytes_of(&core, &listed(&core, "Favourites").unwrap()), Ok(jpeg(1)));
    assert_eq!(undo(&sent[0].0).unwrap().applied.len(), 1);
    assert_eq!(listed(&core, "Favourites"), None);
    assert_eq!(undo("0123456789abcdef0123456789abcdef").unwrap_err(), NO_RECORD);
  }

  #[test]
  fn what_is_no_picture_is_refused_in_plain_words() {
    let (_tmp, core) = library();
    let never = |_: &BatchReport| panic!("nothing to send");
    let big = base64_of(&vec![0xff; covers::MAX_BYTES + 1]);
    for (name, text, why) in [
      (
        "Favourites",
        "not base64 !".to_string(),
        "the picture did not arrive whole",
      ),
      (
        "Favourites",
        String::new(),
        "the picture is not a JPEG the app can read",
      ),
      (
        "Favourites",
        base64_of(b"GIF89a and more"),
        "the picture is not a JPEG the app can read",
      ),
      ("Favourites", big.clone(), "the picture is larger than 2 MB"),
      ("Favourites", big.repeat(2), "the picture is larger than 2 MB"),
      ("Nope", base64_of(&jpeg(1)), "No playlist named Nope"),
    ] {
      assert_eq!(set_cover(&core, &args(&core, name, text), never).unwrap_err(), why);
    }
    assert_eq!(
      set_mix(&core, &args(&core, "Nope", String::new()), never).unwrap_err(),
      "No playlist named Nope"
    );
    assert!(core.last_change().unwrap().is_none(), "nothing may be journaled");
    // The largest picture the core takes gets through the text.
    let mut largest = jpeg(1);
    largest.resize(covers::MAX_BYTES, 0);
    assert_eq!(picture_of(&base64_of(&largest)).unwrap().len(), covers::MAX_BYTES);
  }

  #[test]
  fn only_a_cover_of_the_library_is_handed_over() {
    let (tmp, core) = library();
    std::fs::write(tmp.path().join("secret.jpg"), jpeg(1)).unwrap();
    for bad in [
      "",
      "../../secret.jpg",
      "..\\..\\..\\secret.jpg",
      "a6b105e38ec97167.000000000000001-00000000.jpg",
    ] {
      assert!(bytes_of(&core, bad).is_err(), "{bad}");
    }
    // One that arrived broken is an error, so the page shows the mix.
    let pl = set_cover(&core, &args(&core, "Focus", base64_of(&jpeg(1))), |_| {}).unwrap();
    let cover = pl.cover.unwrap();
    std::fs::write(core.lib.root.join("_Playlists/_covers").join(&cover), b"").unwrap();
    assert!(bytes_of(&core, &cover).is_err());
    assert_eq!(listed(&core, "Focus"), Some(cover), "the list itself stays");
  }
}
