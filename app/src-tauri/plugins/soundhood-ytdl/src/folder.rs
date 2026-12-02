//! The folder Android's picker gave, as a path on this phone. The picker answers with a provider and an
//! id of that provider, never with a path; the app works on paths, with the all-files access it has.
//! Kotlin only hands over what the picker said: which path that is, and what is refused, is decided here,
//! where the tests run.

use crate::models::{PickFolderResult, PickerAnswer};
use std::path::Path;

/// Android's own storage: the phone's, an SD card, the Documents folder.
const STORAGE_PROVIDER: &str = "com.android.externalstorage.documents";
/// Android's list of downloads. Only some of its ids hold a path.
const DOWNLOADS_PROVIDER: &str = "com.android.providers.downloads.documents";

pub(crate) const NOT_ON_PHONE: &str = "Soundhood can only use a folder that is stored on this phone.";
pub(crate) const STORAGE_TOP: &str = "That is the top of the storage. Choose a folder in it, or type the path.";
pub(crate) const NO_PATH: &str =
  "Android does not say where that folder is. Choose it under the phone's storage, or type the path.";
pub(crate) const NOT_USABLE: &str = "Soundhood cannot use that folder.";
pub(crate) const BLANK_AT_END: &str = "The folder's name ends with a space. Rename it, then choose it again.";
pub(crate) const NOT_FOUND: &str = "That folder was not found on this phone.";
pub(crate) const NOT_READABLE: &str = "Soundhood cannot read that folder.";
pub(crate) const NO_ACCESS: &str =
  "Soundhood needs access to your files to read your music. Allow it, then choose again.";
pub(crate) const NO_PICKER: &str = "This phone has no folder picker. Type the path of your music folder.";

/// Why a folder is not used, and whether its path, typed, would be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Refusal {
  pub why: &'static str,
  pub type_path: bool,
}

const fn no(why: &'static str) -> Refusal {
  Refusal { why, type_path: false }
}

const fn type_it(why: &'static str) -> Refusal {
  Refusal { why, type_path: true }
}

/// The path behind a picked folder. `storage` is the phone's own storage
/// (`Environment.getExternalStorageDirectory()`), so another profile's is never taken for it. The
/// authority must be the provider's to the letter: one of another profile carries that profile's number.
pub(crate) fn path_of(authority: &str, tree_id: &str, storage: &str) -> Result<String, Refusal> {
  let storage = storage.trim_end_matches('/');
  if !storage.starts_with('/') {
    return Err(no(NOT_USABLE));
  }
  match authority {
    STORAGE_PROVIDER => {
      let (volume, rest) = tree_id.split_once(':').ok_or(no(NOT_ON_PHONE))?;
      match volume {
        "primary" => inside(storage, rest),
        // The Documents folder itself is a folder like any other.
        "home" if rest.is_empty() => Ok(format!("{storage}/Documents")),
        "home" => inside(&format!("{storage}/Documents"), rest),
        card if is_card(card) => inside(&format!("/storage/{card}"), rest),
        _ => Err(no(NOT_ON_PHONE)),
      }
    }
    DOWNLOADS_PROVIDER => {
      // "raw:" is the one kind of id there that holds a path.
      let path = tree_id.strip_prefix("raw:").ok_or(type_it(NO_PATH))?;
      let path = path.trim_end_matches('/');
      if path == storage {
        return Err(type_it(STORAGE_TOP));
      }
      if let Some(rest) = path.strip_prefix(&format!("{storage}/")) {
        return inside(storage, rest);
      }
      let (card, rest) = path
        .strip_prefix("/storage/")
        .map(|p| p.split_once('/').unwrap_or((p, "")))
        .filter(|(card, _)| is_card(card))
        .ok_or(no(NOT_ON_PHONE))?;
      inside(&format!("/storage/{card}"), rest)
    }
    _ => Err(no(NOT_ON_PHONE)),
  }
}

/// An SD card's id ("1A2B-3C4D", longer on a card that is not FAT): hex digits and dashes, so "emulated",
/// "self" or ".." is none.
fn is_card(volume: &str) -> bool {
  (8..=36).contains(&volume.len()) && volume.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The folder `rest` in the storage `top`: plain names only, at least one.
fn inside(top: &str, rest: &str) -> Result<String, Refusal> {
  let rest = rest.trim_end_matches('/');
  if rest.is_empty() {
    return Err(type_it(STORAGE_TOP));
  }
  if rest
    .split('/')
    .any(|name| name.is_empty() || name == "." || name == ".." || name.chars().any(char::is_control))
  {
    return Err(no(NOT_USABLE));
  }
  // The app trims a folder's path, so this would become another folder.
  if rest.ends_with(char::is_whitespace) {
    return Err(no(BLANK_AT_END));
  }
  Ok(format!("{top}/{rest}"))
}

/// The id under which Android's picker knows `folder`, for where it opens; "" when it has none (the test
/// library, an empty or odd path), and the picker then opens where it was last.
pub(crate) fn start_id(folder: &str) -> String {
  let folder = folder.trim().trim_end_matches('/');
  if folder.split('/').any(|name| name == "." || name == "..") {
    return String::new();
  }
  let rest = match folder.strip_prefix("/storage/") {
    Some(rest) => rest,
    None => match folder.strip_prefix("/sdcard") {
      Some("") => return "primary:".into(),
      Some(rest) if rest.starts_with('/') => return format!("primary:{}", &rest[1..]),
      _ => return String::new(),
    },
  };
  let (volume, rest) = rest.split_once('/').unwrap_or((rest, ""));
  if is_card(volume) {
    return format!("{volume}:{rest}");
  }
  if volume != "emulated" {
    return String::new();
  }
  let (user, rest) = rest.split_once('/').unwrap_or((rest, ""));
  if user.is_empty() || !user.chars().all(|c| c.is_ascii_digit()) {
    return String::new();
  }
  format!("primary:{rest}")
}

/// A folder that is there and can be listed.
fn check(path: &Path) -> Result<(), Refusal> {
  if !path.is_dir() {
    return Err(no(NOT_FOUND));
  }
  std::fs::read_dir(path).map(|_| ()).map_err(|_| no(NOT_READABLE))
}

/// What the page is told about what the picker said (`FolderPicker.kt` sends these words).
pub(crate) fn result(said: &PickerAnswer) -> PickFolderResult {
  let refused = |r: Refusal| PickFolderResult::Refused {
    why: r.why.into(),
    type_path: r.type_path,
  };
  match said.end.as_str() {
    "picked" => match path_of(&said.authority, &said.tree_id, &said.storage)
      .and_then(|path| check(Path::new(&path)).map(|()| path))
    {
      Ok(path) => PickFolderResult::Picked { path },
      Err(r) => refused(r),
    },
    "noAccess" => refused(no(NO_ACCESS)),
    "noPicker" => refused(type_it(NO_PICKER)),
    _ => PickFolderResult::Closed,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const ROOT: &str = "/storage/emulated/0";

  fn storage(id: &str) -> Result<String, Refusal> {
    path_of(STORAGE_PROVIDER, id, ROOT)
  }

  fn downloads(id: &str) -> Result<String, Refusal> {
    path_of(DOWNLOADS_PROVIDER, id, ROOT)
  }

  #[test]
  fn a_folder_of_the_phones_storage_is_its_path() {
    for (id, path) in [
      ("primary:Music", "/storage/emulated/0/Music"),
      ("primary:Some/Folder", "/storage/emulated/0/Some/Folder"),
      ("primary:Some/Folder/", "/storage/emulated/0/Some/Folder"),
      ("primary:My Music (old), 2", "/storage/emulated/0/My Music (old), 2"),
      ("primary:Música/Ελλάδα", "/storage/emulated/0/Música/Ελλάδα"),
      ("primary:Live..2024/...", "/storage/emulated/0/Live..2024/..."),
      ("primary:a:b", "/storage/emulated/0/a:b"),
      ("primary: lead", "/storage/emulated/0/ lead"),
    ] {
      assert_eq!(storage(id).as_deref(), Ok(path), "{id}");
    }
  }

  #[test]
  fn another_user_of_the_phone_has_a_storage_of_its_own() {
    assert_eq!(
      path_of(STORAGE_PROVIDER, "primary:Music", "/storage/emulated/10/").as_deref(),
      Ok("/storage/emulated/10/Music")
    );
  }

  #[test]
  fn a_folder_of_an_sd_card_is_its_path() {
    assert_eq!(
      storage("1A2B-3C4D:Music/Live").as_deref(),
      Ok("/storage/1A2B-3C4D/Music/Live")
    );
    // A card that is not FAT has a longer id.
    assert_eq!(
      storage("01d4f1c2abcdef00:Music").as_deref(),
      Ok("/storage/01d4f1c2abcdef00/Music")
    );
    assert_eq!(
      storage("8f3a2b1c-0d4e-4f5a-9b6c-7d8e9f0a1b2c:Music").as_deref(),
      Ok("/storage/8f3a2b1c-0d4e-4f5a-9b6c-7d8e9f0a1b2c/Music")
    );
  }

  #[test]
  fn the_documents_shortcut_is_the_documents_folder() {
    assert_eq!(storage("home:Sub").as_deref(), Ok("/storage/emulated/0/Documents/Sub"));
    assert_eq!(storage("home:").as_deref(), Ok("/storage/emulated/0/Documents"));
  }

  #[test]
  fn a_path_from_the_downloads_list_is_taken() {
    assert_eq!(
      downloads("raw:/storage/emulated/0/Download/Music").as_deref(),
      Ok("/storage/emulated/0/Download/Music")
    );
    assert_eq!(
      downloads("raw:/storage/1A2B-3C4D/Music/").as_deref(),
      Ok("/storage/1A2B-3C4D/Music")
    );
  }

  #[test]
  fn the_downloads_list_without_a_path_says_so() {
    for id in [
      "downloads",
      "msd:1000000123",
      "msf:12",
      "",
      "/storage/emulated/0/Download",
    ] {
      assert_eq!(downloads(id), Err(type_it(NO_PATH)), "{id:?}");
    }
  }

  #[test]
  fn what_is_not_on_this_phone_is_refused() {
    for (authority, id) in [
      ("com.google.android.apps.docs.storage", "acc=1;doc=encoded=abc"),
      ("com.example.cloud.documents", "primary:Music"),
      ("com.android.mtp.documents", "12"),
      ("com.android.providers.media.documents", "bucket:12"),
      // A look-alike is not the provider.
      ("com.android.externalstorage.documents.evil", "primary:Music"),
      ("COM.ANDROID.EXTERNALSTORAGE.DOCUMENTS", "primary:Music"),
      ("", "primary:Music"),
    ] {
      assert_eq!(path_of(authority, id, ROOT), Err(no(NOT_ON_PHONE)), "{authority} {id}");
    }
    // Another profile's provider carries its number in front.
    let other_profile = format!("10{}{STORAGE_PROVIDER}", '@');
    assert_eq!(path_of(&other_profile, "primary:Music", ROOT), Err(no(NOT_ON_PHONE)));
    for id in [
      "",
      "Music",
      "primary",
      "Primary:Music",
      ":Music",
      "emulated:0/Music",
      "self:primary/Music",
      "..:Music",
      "../..:Music",
      "1A2B:Music",
      "1A2B-3C4D/..:Music",
      "enc\u{0}-3C4D:Music",
    ] {
      assert_eq!(storage(id), Err(no(NOT_ON_PHONE)), "{id:?}");
    }
    for path in [
      "/storage/emulated/10/Music",
      "/storage/emulated",
      "/storage/self/primary/Music",
      "/storage/emulated/0Music",
      "/storage/../data/Music",
      "/data/data/com.example/files",
      "/sdcard/Music",
      "Music",
      "",
    ] {
      assert_eq!(downloads(&format!("raw:{path}")), Err(no(NOT_ON_PHONE)), "{path:?}");
    }
  }

  #[test]
  fn the_top_of_a_storage_is_refused() {
    for id in ["primary:", "primary:/", "primary:///", "1A2B-3C4D:", "1A2B-3C4D:/"] {
      assert_eq!(storage(id), Err(type_it(STORAGE_TOP)), "{id:?}");
    }
    for path in [
      "/storage/emulated/0",
      "/storage/emulated/0/",
      "/storage/1A2B-3C4D",
      "/storage/1A2B-3C4D/",
    ] {
      assert_eq!(downloads(&format!("raw:{path}")), Err(type_it(STORAGE_TOP)), "{path:?}");
    }
  }

  #[test]
  fn path_tricks_are_refused() {
    for rest in [
      "..",
      "../0/Music",
      "Music/..",
      "Music/../../x",
      ".",
      "./Music",
      "Music/./x",
      "/Music",
      "Music//x",
      "Mu\u{0}sic",
      "Mu\nsic",
    ] {
      for id in [
        format!("primary:{rest}"),
        format!("1A2B-3C4D:{rest}"),
        format!("home:{rest}"),
      ] {
        assert_eq!(storage(&id), Err(no(NOT_USABLE)), "{id:?}");
      }
      let raw = format!("raw:{ROOT}/{rest}");
      assert_eq!(downloads(&raw), Err(no(NOT_USABLE)), "{raw:?}");
    }
    for root in ["", "/", "storage/emulated/0"] {
      assert_eq!(
        path_of(STORAGE_PROVIDER, "primary:Music", root),
        Err(no(NOT_USABLE)),
        "{root:?}"
      );
    }
  }

  #[test]
  fn a_name_the_app_would_cut_short_is_refused() {
    assert_eq!(storage("primary:Music "), Err(no(BLANK_AT_END)));
    assert_eq!(storage("primary:Music\u{a0}"), Err(no(BLANK_AT_END)));
    // Only the end is cut.
    assert_eq!(
      storage("primary:Music /x").as_deref(),
      Ok("/storage/emulated/0/Music /x")
    );
  }

  #[test]
  fn the_picker_opens_at_the_present_folder() {
    for (folder, id) in [
      ("/storage/emulated/0/Music", "primary:Music"),
      ("/storage/emulated/0/Music/", "primary:Music"),
      (" /storage/emulated/10/Some/Folder", "primary:Some/Folder"),
      ("/storage/emulated/0", "primary:"),
      ("/sdcard", "primary:"),
      ("/sdcard/Music", "primary:Music"),
      ("/storage/1A2B-3C4D/Music", "1A2B-3C4D:Music"),
      ("/storage/1A2B-3C4D", "1A2B-3C4D:"),
      // Nothing the picker knows.
      ("", ""),
      ("/", ""),
      ("/storage", ""),
      ("/storage/emulated", ""),
      ("/storage/emulated/x/Music", ""),
      ("/storage/self/primary/Music", ""),
      ("/sdcardx/Music", ""),
      ("/data/user/0/com.example/files/fixture-library", ""),
      ("/storage/emulated/0/../10/Music", ""),
      ("C:\\Music", ""),
    ] {
      assert_eq!(start_id(folder), id, "{folder:?}");
    }
  }

  #[test]
  fn what_the_picker_opens_at_is_what_it_gives_back() {
    for folder in [
      "/storage/emulated/0/Music",
      "/storage/emulated/0/A/B c",
      "/storage/1A2B-3C4D/Music",
    ] {
      assert_eq!(storage(&start_id(folder)).as_deref(), Ok(folder));
    }
  }

  fn said(end: &str) -> PickerAnswer {
    PickerAnswer {
      end: end.into(),
      ..Default::default()
    }
  }

  #[test]
  fn each_end_of_the_picker_has_its_answer() {
    let refused = |why: &str, type_path| PickFolderResult::Refused {
      why: why.into(),
      type_path,
    };
    assert_eq!(result(&said("closed")), PickFolderResult::Closed);
    assert_eq!(result(&said("")), PickFolderResult::Closed);
    assert_eq!(result(&said("noAccess")), refused(NO_ACCESS, false));
    assert_eq!(result(&said("noPicker")), refused(NO_PICKER, true));
    // An answer without its parts is no folder.
    assert_eq!(result(&said("picked")), refused(NOT_USABLE, false));
    // A folder that is not there (any more).
    let gone = PickerAnswer {
      authority: STORAGE_PROVIDER.into(),
      tree_id: "primary:No such folder".into(),
      storage: "/nowhere/on this machine".into(),
      ..said("picked")
    };
    assert_eq!(result(&gone), refused(NOT_FOUND, false));
  }

  #[test]
  fn only_a_folder_that_is_there_is_taken() {
    let tmp = std::env::temp_dir().join(format!("soundhood-ytdl-folder-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    assert_eq!(check(&tmp), Ok(()));
    let file = tmp.join("song.mp3");
    std::fs::write(&file, b"").unwrap();
    assert_eq!(check(&file), Err(no(NOT_FOUND)));
    assert_eq!(check(&tmp.join("missing")), Err(no(NOT_FOUND)));
    std::fs::remove_dir_all(&tmp).unwrap();
  }

  #[cfg(unix)]
  #[test]
  fn a_folder_that_can_be_listed_is_picked_with_its_path() {
    let tmp = std::env::temp_dir().join(format!("soundhood-ytdl-picked-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("Music")).unwrap();
    let here = PickerAnswer {
      authority: STORAGE_PROVIDER.into(),
      tree_id: "primary:Music".into(),
      storage: tmp.to_string_lossy().into_owned(),
      ..said("picked")
    };
    let path = format!("{}/Music", tmp.to_string_lossy());
    assert_eq!(result(&here), PickFolderResult::Picked { path });
    std::fs::remove_dir_all(&tmp).unwrap();
  }

  #[test]
  fn the_page_reads_the_answer_by_these_names() {
    let json = |r: PickFolderResult| serde_json::to_value(r).unwrap();
    assert_eq!(
      json(PickFolderResult::Picked { path: "/m".into() }),
      serde_json::json!({ "end": "picked", "path": "/m" })
    );
    assert_eq!(json(PickFolderResult::Closed), serde_json::json!({ "end": "closed" }));
    assert_eq!(
      json(PickFolderResult::Refused {
        why: "no".into(),
        type_path: true
      }),
      serde_json::json!({ "end": "refused", "why": "no", "typePath": true })
    );
  }
}
