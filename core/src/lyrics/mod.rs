//! A song's lyrics, read from what the user already has: a `.lrc` beside the audio file, else a
//! `.txt`, else the lyrics in its tags. Reads only, and only inside the library root; nothing here
//! looks anything up online. Contract: core/CONTRACT.md.

mod lrc;

use crate::error::{Error, Result};
use crate::ingest::companions;
use crate::model::RelPath;
use crate::{fs, tags};
use serde::Serialize;
use std::io::Read;
use std::path::Path;

/// The most one lyrics source may hold. A longer file is not lyrics and is left alone.
pub const MAX_BYTES: u64 = 1024 * 1024;

/// Timed lyrics have a time on every line, plain ones on none.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LyricsKind {
  Timed,
  Plain,
}

/// One line. An empty text is a break (a pause between verses).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LyricLine {
  /// Seconds from the start of the song; `None` in plain lyrics.
  pub time: Option<f64>,
  pub text: String,
}

/// What the player shows for one song.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Lyrics {
  pub kind: LyricsKind,
  /// Written by a speech recogniser, not a person (a first line `[re:yt-asr]`).
  pub generated: bool,
  pub lines: Vec<LyricLine>,
}

/// Whether the app would show `bytes`, as a lyrics file, and as which kind.
pub(crate) fn kind_of(bytes: &[u8]) -> Option<LyricsKind> {
  if bytes.len() as u64 > MAX_BYTES {
    return None;
  }
  lrc::parse_bytes(bytes).map(|l| l.kind)
}

/// `text` without the lines at its start that would mark it as written by a speech recogniser.
pub(crate) fn not_generated(text: &str) -> &str {
  lrc::without_generated_mark(text)
}

/// The lyrics of the audio file `abs` in the library at `root`, or `None`. The first source that
/// holds any words wins: `<stem>.lrc`, `<stem>.txt` (both matched whatever the case of their
/// extension), then the tags. A source that cannot be read, is too long or is not text is passed over.
pub fn find(root: &Path, abs: &Path) -> Result<Option<Lyrics>> {
  let track = RelPath::from_abs(root, abs)?;
  if !fs::is_audio_file(track.file_name()) {
    return Err(Error::InvalidPath(format!("{track} is not a song")));
  }
  let abs = track.to_abs(root);
  if !abs.is_file() {
    return Err(Error::NotFound(track.to_string()));
  }
  if !really_inside(root, &abs) {
    return Err(Error::InvalidPath(format!("{track} is outside the library folder")));
  }
  // A folder that cannot be listed still leaves the tags.
  let beside = companions::of(root, &track).unwrap_or_default();
  for ext in [".lrc", ".txt"] {
    for file in beside.iter().filter(|c| c.suffix.eq_ignore_ascii_case(ext)) {
      let found = read_capped(&file.rel.to_abs(root)).and_then(|bytes| lrc::parse_bytes(&bytes));
      if found.is_some() {
        return Ok(found);
      }
    }
  }
  Ok(embedded(&abs))
}

/// The lyrics in the tags: timed ones before plain ones, when the file holds both.
fn embedded(abs: &Path) -> Option<Lyrics> {
  let mut found: Vec<Lyrics> = tags::lyrics(abs)
    .unwrap_or_default()
    .iter()
    .filter(|text| text.len() as u64 <= MAX_BYTES)
    .filter_map(|text| lrc::parse(text))
    .collect();
  let at = found.iter().position(|l| l.kind == LyricsKind::Timed).unwrap_or(0);
  (!found.is_empty()).then(|| found.swap_remove(at))
}

/// The whole file, or `None` when it is longer than `MAX_BYTES` or cannot be read. The cap holds
/// while reading, so a file that grows meanwhile cannot get past it.
fn read_capped(abs: &Path) -> Option<Vec<u8>> {
  let file = std::fs::File::open(abs).ok()?;
  let mut bytes = Vec::new();
  file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
  (bytes.len() as u64 <= MAX_BYTES).then_some(bytes)
}

/// False when a linked folder leads out of the library. A root the system cannot resolve (some
/// virtual drives) leaves it at the path check `RelPath` already made.
fn really_inside(root: &Path, abs: &Path) -> bool {
  match root.canonicalize() {
    Ok(root) => abs.canonicalize().is_ok_and(|a| a.starts_with(root)),
    Err(_) => true,
  }
}

#[cfg(test)]
mod tests;
