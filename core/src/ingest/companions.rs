//! Same-stem companion files of a track (`<stem>.lrc`, `<stem>.txt`, `<stem>.lyricsfile.yaml`):
//! they travel with it on a move or rename and go to the bin with it on a delete. New lyrics are only
//! ever written where there is none of them ([`taken`]).

use crate::error::Result;
use crate::model::RelPath;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// The suffixes (after the track's stem) that make a file a companion.
const SUFFIXES: [&str; 3] = [".lrc", ".txt", ".lyricsfile.yaml"];

/// One companion: where it is, and the suffix as spelled on disk (kept when it moves).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Companion {
  pub rel: RelPath,
  pub suffix: String,
}

impl Companion {
  /// Where this companion goes when its track becomes `track_to`: same suffix, new stem and folder.
  pub fn follow(&self, track_to: &RelPath) -> Result<RelPath> {
    beside(track_to, &self.suffix)
  }
}

/// The path of `track`'s companion with this suffix: its stem as on disk, its folder.
pub(crate) fn beside(track: &RelPath, suffix: &str) -> Result<RelPath> {
  let name = format!("{}{suffix}", stem(track.file_name()));
  match track.parent() {
    Some(dir) => dir.join(&name),
    None => RelPath::new(&name),
  }
}

/// What a song and its companions share: the folder and the stem, in comparison form.
pub(crate) fn stem_key(rel: &RelPath) -> String {
  let name = key(rel.file_name());
  let own = SUFFIXES.iter().find_map(|s| name.strip_suffix(s));
  let folder = rel.parent().map(|p| p.key()).unwrap_or_default();
  format!("{folder}/{}", own.unwrap_or_else(|| stem(&name)))
}

/// A file name that ends like a companion's.
pub(crate) fn is_companion_name(name: &str) -> bool {
  let name = key(name);
  SUFFIXES.iter().any(|s| name.len() > s.len() && name.ends_with(s))
}

/// The name of anything that already sits where one of `track`'s companions would (any of the three
/// suffixes, in any case or Unicode form; a folder or a link counts too). `None`: the place is free.
pub(crate) fn taken(root: &Path, track: &RelPath) -> Result<Option<String>> {
  let track_stem = key(stem(track.file_name()));
  let dir = match track.parent() {
    Some(p) => p.to_abs(root),
    None => root.to_path_buf(),
  };
  for entry in std::fs::read_dir(&dir)? {
    let name = entry?.file_name().to_string_lossy().to_string();
    let rest = key(&name).strip_prefix(track_stem.as_str()).map(str::to_string);
    if rest.is_some_and(|rest| SUFFIXES.contains(&rest.as_str())) {
      return Ok(Some(name));
    }
  }
  Ok(None)
}

/// The track's file name without its extension (`Song - Artist.m4a` -> `Song - Artist`).
fn stem(name: &str) -> &str {
  match name.rsplit_once('.') {
    Some((s, _)) if !s.is_empty() => s,
    _ => name,
  }
}

fn key(s: &str) -> String {
  s.nfc().collect::<String>().to_lowercase()
}

/// The companions of `track` in its folder, matched case-insensitively (NFC) so `Song.LRC` is
/// found and keeps its spelling. Sorted, so batches journal them in a stable order.
pub(crate) fn of(root: &Path, track: &RelPath) -> Result<Vec<Companion>> {
  let track_stem = key(stem(track.file_name()));
  let dir = match track.parent() {
    Some(p) => p.to_abs(root),
    None => root.to_path_buf(),
  };
  let mut out = Vec::new();
  for entry in std::fs::read_dir(&dir)? {
    let entry = entry?;
    if !entry.file_type()?.is_file() {
      continue;
    }
    let name = entry.file_name().to_string_lossy().to_string();
    let lower = key(&name);
    for suffix in SUFFIXES {
      if lower.strip_prefix(track_stem.as_str()) == Some(suffix) {
        // The on-disk spelling of the suffix: the same number of chars at the end of the name.
        let n = suffix.chars().count();
        let on_disk: String = name
          .chars()
          .rev()
          .take(n)
          .collect::<Vec<_>>()
          .into_iter()
          .rev()
          .collect();
        let rel = match track.parent() {
          Some(p) => p.join(&name)?,
          None => RelPath::new(&name)?,
        };
        out.push(Companion { rel, suffix: on_disk });
      }
    }
  }
  out.sort_by(|a, b| a.rel.cmp(&b.rel));
  Ok(out)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn anything_that_sits_where_lyrics_would_go_takes_the_place() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Chill");
    std::fs::create_dir_all(&dir).unwrap();
    let song = |name: &str| RelPath::new(&format!("Chill/{name}")).unwrap();
    for other in ["One.m4a", "One (Live).lrc", "One.jpg", "Two.lyrics"] {
      std::fs::write(dir.join(other), b"x").unwrap();
    }
    assert_eq!(taken(d.path(), &song("One.m4a")).unwrap(), None);
    assert_eq!(taken(d.path(), &song("Two.m4a")).unwrap(), None);
    for (name, file) in [
      ("Three.m4a", "Three.LRC"),
      ("Four.mp3", "four.Txt"),
      ("Five.mp3", "Five.lyricsfile.yaml"),
      // The same letter, composed and decomposed.
      ("Caf\u{e9}.mp3", "Cafe\u{301}.lrc"),
    ] {
      std::fs::write(dir.join(file), b"x").unwrap();
      assert_eq!(taken(d.path(), &song(name)).unwrap().as_deref(), Some(file), "{name}");
    }
    std::fs::create_dir(dir.join("Six.txt")).unwrap();
    assert!(taken(d.path(), &song("Six.m4a")).unwrap().is_some(), "a folder too");
    assert!(taken(d.path(), &RelPath::new("Nowhere/Song.m4a").unwrap()).is_err());
  }

  #[test]
  fn a_song_and_its_lyrics_share_a_key() {
    let key = |s: &str| stem_key(&RelPath::new(s).unwrap());
    for lyrics in ["Chill/A.b.lrc", "chill/a.B.TXT", "Chill/A.b.lyricsfile.yaml"] {
      assert_eq!(key("Chill/A.b.m4a"), key(lyrics), "{lyrics}");
    }
    assert_ne!(key("Chill/A.b.m4a"), key("Pop/A.b.lrc"));
    assert_ne!(key("A.m4a"), key("A (Live).lrc"));
    let at = beside(&RelPath::new("Chill/A.b.m4a").unwrap(), ".lrc").unwrap();
    assert_eq!(at.as_str(), "Chill/A.b.lrc");
    assert_eq!(
      beside(&RelPath::new("x.m4a").unwrap(), ".txt").unwrap().as_str(),
      "x.txt"
    );
  }

  #[test]
  fn finds_same_stem_lyrics_files_and_follows_the_track() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Chill");
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
      "Song - Artist.m4a",
      "Song - Artist.LRC",
      "Song - Artist.txt",
      "Song - Artist.lyricsfile.yaml",
      "Song - Artist (Live).lrc",
      "Song - Artist.jpg",
      "Other.lrc",
    ] {
      std::fs::write(dir.join(f), b"x").unwrap();
    }
    let track = RelPath::new("Chill/Song - Artist.m4a").unwrap();
    let found = of(d.path(), &track).unwrap();
    let rels: Vec<&str> = found.iter().map(|c| c.rel.as_str()).collect();
    assert_eq!(
      rels,
      vec![
        "Chill/Song - Artist.LRC",
        "Chill/Song - Artist.lyricsfile.yaml",
        "Chill/Song - Artist.txt"
      ]
    );
    let to = RelPath::new("Pop/New Name.m4a").unwrap();
    assert_eq!(found[0].follow(&to).unwrap().as_str(), "Pop/New Name.LRC");
    assert_eq!(found[1].follow(&to).unwrap().as_str(), "Pop/New Name.lyricsfile.yaml");
    let root_to = RelPath::new("x.m4a").unwrap();
    assert_eq!(found[2].follow(&root_to).unwrap().as_str(), "x.txt");
  }
}
