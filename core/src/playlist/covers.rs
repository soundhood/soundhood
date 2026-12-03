//! Playlist covers the user chose: `_Playlists/_covers/`, the read side. The writes are `ingest::cover`.
//!
//! A cover file is never changed once written. A sync compares sizes and copies down before up, so it would put
//! one rewritten file over a newer one of it; files that never change cannot be taken back that way.
//! `<key>.<time>-<id>.jpg` is a picture, `<key>.<time>-<id>.mix` means "the default mix"; the newest of a key,
//! by time and then id, is the playlist's cover. A playlist without files has the mix.

use crate::error::{Error, Result};
use crate::fs::{PLAYLISTS_DIR, TMP_PREFIX};
use crate::model::{path_key, Library, Platform, PlaylistFile, RelPath};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The folder inside `_Playlists/`.
pub const COVERS_DIR: &str = "_covers";
/// The most bytes a picture may have.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
/// The longest side a picture may have, in pixels.
pub const MAX_SIDE: u32 = 2048;
/// The shortest side a picture may have, in pixels.
pub const MIN_SIDE: u32 = 64;

const NOMEDIA: &str = ".nomedia";
const KEY_LEN: usize = 16;
/// Enough for any date, so that names sort as text.
const TIME_LEN: usize = 15;
const ID_LEN: usize = 8;
/// The last time a name can hold.
pub(crate) const LAST_TIME: u64 = 999_999_999_999_999;

/// What a playlist of this name keeps its covers under. Names that differ only in case or Unicode form are one
/// playlist.
pub fn key(name: &str) -> String {
  let hash = blake3::hash(path_key(name).as_bytes()).to_hex();
  hash.as_str()[..KEY_LEN].to_string()
}

/// One cover file, by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverFile {
  pub key: String,
  /// Unix milliseconds; one more than the newest before it when the clock is behind.
  pub time: u64,
  pub id: String,
  /// The default mix, not a picture.
  pub mix: bool,
}

impl CoverFile {
  /// Only a name of the exact shape is one; anything else in the folder is left alone.
  pub fn parse(name: &str) -> Option<CoverFile> {
    let (rest, mix) = match name.strip_suffix(".mix") {
      Some(rest) => (rest, true),
      None => (name.strip_suffix(".jpg")?, false),
    };
    let (key, rest) = rest.split_once('.')?;
    let (time, id) = rest.split_once('-')?;
    let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let digits = time.len() == TIME_LEN && time.bytes().all(|b| b.is_ascii_digit());
    if !hex(key, KEY_LEN) || !hex(id, ID_LEN) || !digits {
      return None;
    }
    Some(CoverFile {
      key: key.to_string(),
      time: time.parse().ok()?,
      id: id.to_string(),
      mix,
    })
  }

  pub fn name(&self) -> String {
    let ext = if self.mix { "mix" } else { "jpg" };
    format!("{}.{:0width$}-{}.{ext}", self.key, self.time, self.id, width = TIME_LEN)
  }

  pub(crate) fn rel(&self) -> Result<RelPath> {
    RelPath::new(&format!("{PLAYLISTS_DIR}/{COVERS_DIR}/{}", self.name()))
  }

  fn newer_than(&self, other: &CoverFile) -> bool {
    (self.time, &self.id) > (other.time, &other.id)
  }
}

pub(crate) fn dir(root: &Path) -> PathBuf {
  root.join(PLAYLISTS_DIR).join(COVERS_DIR)
}

/// The newest cover file of every key; none when there is no folder.
fn newest(root: &Path) -> Result<HashMap<String, CoverFile>> {
  let mut out: HashMap<String, CoverFile> = HashMap::new();
  let entries = match std::fs::read_dir(dir(root)) {
    Ok(entries) => entries,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
    Err(e) => return Err(e.into()),
  };
  for entry in entries {
    let Some(file) = entry?.file_name().to_str().and_then(CoverFile::parse) else {
      continue;
    };
    if out.get(&file.key).is_none_or(|known| file.newer_than(known)) {
      out.insert(file.key.clone(), file);
    }
  }
  Ok(out)
}

/// The cover file the playlist `name` has now, a picture or the mix; `None` when none was ever chosen.
pub(crate) fn current(root: &Path, name: &str) -> Result<Option<CoverFile>> {
  Ok(newest(root)?.remove(&key(name)))
}

/// Fills in which picture each playlist shows. A folder that cannot be read means the mix: a cover is never a
/// reason for a list to fail.
pub fn fill(root: &Path, playlists: &mut [PlaylistFile]) {
  let covers = newest(root).unwrap_or_default();
  for p in playlists {
    p.cover = covers.get(&key(&p.name)).filter(|c| !c.mix).map(CoverFile::name);
  }
}

/// The picture a playlist's `cover` names. An error when it is no such name, not there or no picture (the app then
/// shows the mix).
pub fn picture(root: &Path, cover: &str) -> Result<Vec<u8>> {
  let file = CoverFile::parse(cover)
    .filter(|f| !f.mix)
    .ok_or_else(|| Error::InvalidPath("not a playlist cover".into()))?;
  let abs = dir(root).join(file.name());
  // Never a huge file into memory, whatever lies there.
  if std::fs::metadata(&abs)?.len() > MAX_BYTES as u64 {
    return Err(Error::Refused(TOO_MANY_BYTES.into()));
  }
  let bytes = std::fs::read(&abs)?;
  check(&bytes)?;
  Ok(bytes)
}

const TOO_MANY_BYTES: &str = "the picture is larger than 2 MB";

/// Whether the app takes `bytes` for a cover: a JPEG within the limits above.
pub fn check(bytes: &[u8]) -> Result<()> {
  let no = |why: &str| Err(Error::Refused(why.into()));
  if bytes.len() > MAX_BYTES {
    return no(TOO_MANY_BYTES);
  }
  match jpeg_size(bytes) {
    None => no("the picture is not a JPEG the app can read"),
    Some((w, h)) if w > MAX_SIDE || h > MAX_SIDE => no("the picture is larger than 2048 x 2048 pixels"),
    Some((w, h)) if w < MIN_SIDE || h < MIN_SIDE => no("the picture is smaller than 64 x 64 pixels"),
    Some(_) if !is_whole(bytes) => no("the picture is not whole"),
    Some(_) => Ok(()),
  }
}

/// The end mark is there, with nothing but zeros behind it. A web view draws half a picture without a word, so one a
/// sync has brought only in part is told by this.
fn is_whole(bytes: &[u8]) -> bool {
  let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |at| at + 1);
  bytes[..end].ends_with(&[0xff, 0xd9])
}

/// Width and height from a JPEG's frame header. Only the frames a web view draws count (baseline, extended and
/// progressive, 8 bits).
fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
  if !b.starts_with(&[0xff, 0xd8, 0xff]) {
    return None;
  }
  let mut at = 2;
  loop {
    if *b.get(at)? != 0xff {
      return None;
    }
    // Any number of fill bytes may stand before a marker.
    while *b.get(at)? == 0xff {
      at += 1;
    }
    let marker = b[at];
    at += 1;
    let len = usize::from(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]));
    let part = b.get(at..at + len).filter(|p| p.len() >= 2)?;
    match marker {
      0xc0..=0xc2 => {
        let (precision, colours) = (*part.get(2)?, *part.get(7)?);
        let side = |i: usize| u32::from(u16::from_be_bytes([part[i], part[i + 1]]));
        let (h, w) = (side(3), side(5));
        let whole = len == 8 + 3 * usize::from(colours) && matches!(colours, 1 | 3 | 4);
        return (precision == 8 && whole && w > 0 && h > 0).then_some((w, h));
      }
      // Tables and notes. The rest are other kinds of frame, the picture data, or no marker for here.
      0xc4 | 0xdb | 0xdd | 0xe0..=0xef | 0xfe => at += len,
      _ => return None,
    }
  }
}

/// The spelling on disk of the playlist `name` names (any `.m3u8` or `.m3u`, whoever wrote it), or `None`. A file of
/// exactly that name wins over one that differs in case or Unicode form.
pub(crate) fn playlist_on_disk(root: &Path, name: &str) -> Result<Option<String>> {
  let entries = match std::fs::read_dir(root.join(PLAYLISTS_DIR)) {
    Ok(entries) => entries,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
    Err(e) => return Err(e.into()),
  };
  let want = path_key(name);
  let mut found: Option<String> = None;
  for entry in entries {
    let entry = entry?;
    let file = entry.file_name();
    let Some((stem, ext)) = file.to_str().and_then(|f| f.rsplit_once('.')) else {
      continue;
    };
    let list = ext.eq_ignore_ascii_case("m3u8") || ext.eq_ignore_ascii_case("m3u");
    if !list || stem.starts_with(TMP_PREFIX) || path_key(stem) != want || !entry.path().is_file() {
      continue;
    }
    if stem == name {
      return Ok(Some(stem.to_string()));
    }
    found = Some(found.map_or_else(|| stem.to_string(), |f| f.min(stem.to_string())));
  }
  Ok(found)
}

/// Keeps the covers out of the phone's gallery: an empty `.nomedia` in the folder, whenever the folder is there
/// without one. A sync never carries it, so each phone makes its own. Best effort, and nothing on a PC.
pub(crate) fn keep_out_of_gallery(lib: &Library) {
  let dir = dir(&lib.root);
  if lib.platform == Platform::Android && dir.is_dir() {
    mark(&dir);
  }
}

/// Before a sync brings covers to a phone: the folder with its marker, so that the gallery sees none of them. Best
/// effort. A library that is not there is not made.
pub fn before_sync(root: &Path) {
  let dir = dir(root);
  if root.is_dir() && std::fs::create_dir_all(&dir).is_ok() {
    mark(&dir);
  }
}

fn mark(dir: &Path) {
  let _ = std::fs::OpenOptions::new()
    .write(true)
    .create_new(true)
    .open(dir.join(NOMEDIA));
}

/// True for that marker. It is not the user's and not on every device, so a manifest leaves it out.
pub(crate) fn is_marker(rel: &RelPath) -> bool {
  rel.key() == path_key(&format!("{PLAYLISTS_DIR}/{COVERS_DIR}/{NOMEDIA}"))
}

#[cfg(test)]
mod tests;
