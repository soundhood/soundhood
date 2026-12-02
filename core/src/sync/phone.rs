//! The phone's files that sync is about. Only names and sizes are read.

use super::scope::{scope, Scope};
use crate::error::{Error, Result};
use crate::fs::APP_DIR;
use crate::model::RelPath;
use std::path::Path;
use walkdir::{DirEntry, WalkDir};

/// One of the phone's files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneFile {
  pub rel: RelPath,
  pub size: u64,
}

/// What [`look`] found.
#[derive(Clone, Debug, Default)]
pub struct PhoneFiles {
  /// Every file whose [`Scope`] is not `Out`, sorted by path.
  pub files: Vec<PhoneFile>,
  /// Files and folders that could not be looked at.
  pub unread: usize,
}

/// Folders nothing in scope can be in.
fn passed_over(e: &DirEntry) -> bool {
  if e.depth() == 0 || !e.file_type().is_dir() {
    return false;
  }
  let name = e.file_name().to_string_lossy();
  name.starts_with('.') || (e.depth() == 1 && name.eq_ignore_ascii_case(APP_DIR))
}

/// Looks through the music folder at `root`. Links are not followed. A folder that cannot be read costs that
/// folder; only a root that cannot be read is an error, so an empty answer never stands for "no access".
pub fn look(root: &Path) -> Result<PhoneFiles> {
  if !std::fs::metadata(root)?.is_dir() {
    return Err(Error::InvalidPath(format!("{} is not a folder", root.display())));
  }
  let mut out = PhoneFiles::default();
  let walk = WalkDir::new(root).min_depth(1).into_iter();
  for entry in walk.filter_entry(|e| !passed_over(e)) {
    let entry = match entry {
      Ok(entry) => entry,
      Err(e) if e.depth() == 0 => return Err(Error::Io(e.into())),
      Err(_) => {
        out.unread += 1;
        continue;
      }
    };
    if !entry.file_type().is_file() {
      continue;
    }
    let Ok(rel) = RelPath::from_abs(root, entry.path()) else {
      out.unread += 1;
      continue;
    };
    if scope(&rel) == Scope::Out {
      continue;
    }
    match entry.metadata() {
      Ok(meta) => out.files.push(PhoneFile { rel, size: meta.len() }),
      Err(_) => out.unread += 1,
    }
  }
  out.files.sort_by(|a, b| a.rel.cmp(&b.rel));
  Ok(out)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn it_finds_what_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Music");
    for (path, bytes) in [
      ("a.mp3", "abc"),
      ("Chill/b.m4a", ""),
      ("Chill/b.lrc", "x"),
      ("Chill/b.txt", "xy"),
      ("Chill/cover.jpg", "no"),
      ("_Playlists/Gym.m3u8", "a.mp3"),
      ("_Playlists/_covers/Gym.jpg", "j"),
      ("_Soundhood/.bin/2026-12/gone.mp3", "no"),
      ("_Soundhood/journal/x/2026-12.jsonl", "no"),
      (".stfolder/x.mp3", "no"),
      ("Chill/.soundhood-tmp-1.m4a", "no"),
    ] {
      let abs = root.join(path);
      std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
      std::fs::write(abs, bytes).unwrap();
    }
    let found = look(&root).unwrap();
    let list: Vec<_> = found.files.iter().map(|f| (f.rel.as_str(), f.size)).collect();
    assert_eq!(
      list,
      [
        ("Chill/b.lrc", 1),
        ("Chill/b.m4a", 0),
        ("Chill/b.txt", 2),
        ("_Playlists/Gym.m3u8", 5),
        ("_Playlists/_covers/Gym.jpg", 1),
        ("a.mp3", 3),
      ]
    );
    assert_eq!(found.unread, 0);
  }

  #[test]
  fn no_folder_is_an_error_not_an_empty_library() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(look(&tmp.path().join("nowhere")).is_err());
    let file = tmp.path().join("file");
    std::fs::write(&file, "x").unwrap();
    assert!(look(&file).is_err());
  }
}
