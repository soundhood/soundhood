//! The change journal: `<root>/_Soundhood/journal/<device-id>/YYYY-MM.jsonl`. Append-only JSON
//! Lines, fsync after every line, one folder per device so two devices never write one file.
//! Readers fold lines by `id`: the last line for an id wins. What a clean-up removed stands on one line
//! only (its ready line) and is kept from there.

use super::{JournalEntry, Kind, PlaylistChange};
use crate::error::{Error, Result};
use crate::fs::{BinRecord, APP_DIR};
use crate::model::{DeviceId, Library, RelPath, TagSet};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// `<root>/_Soundhood/journal`.
fn journal_dir(root: &Path) -> PathBuf {
  root.join(APP_DIR).join("journal")
}

/// The device's own folder.
fn device_dir(root: &Path, device: &DeviceId) -> Result<PathBuf> {
  device_folder(&journal_dir(root), device)
}

/// The folder of one device inside `dir`. The id becomes a folder name, so anything that could leave
/// `dir` (a separator, a leading dot) is refused.
pub(crate) fn device_folder(dir: &Path, device: &DeviceId) -> Result<PathBuf> {
  let id = device.0.as_str();
  if id.is_empty() || id.starts_with('.') || id.contains(['/', '\\', ':']) || id.chars().any(char::is_control) {
    return Err(Error::InvalidPath(format!("device id cannot name a folder: {id:?}")));
  }
  Ok(dir.join(id))
}

/// `YYYY-MM` (UTC) of a unix-milliseconds time: the month file an entry goes to.
fn month_of(ts_ms: i64) -> Result<String> {
  let at = time::OffsetDateTime::from_unix_timestamp(ts_ms.div_euclid(1000)).map_err(Error::other)?;
  at.format(time::macros::format_description!("[year]-[month]"))
    .map_err(Error::other)
}

/// Appends `e` as one line to this device's file for the entry's month and fsyncs it. Only this
/// device's journal is ever written: an entry naming another device is refused.
pub fn append(lib: &Library, e: &JournalEntry) -> Result<()> {
  if e.device != lib.device {
    return Err(Error::Refused(format!(
      "journal entry of device {} written by device {}",
      e.device, lib.device
    )));
  }
  let dir = device_dir(&lib.root, &lib.device)?;
  std::fs::create_dir_all(&dir)?;
  let path = dir.join(format!("{}.jsonl", month_of(e.ts)?));
  let mut line = serde_json::to_string(e)?;
  line.push('\n');
  let mut file = OpenOptions::new().read(true).append(true).create(true).open(&path)?;
  let len = file.metadata()?.len();
  // A crash mid-append can leave a torn last line without its newline: start on a fresh line so
  // the torn bytes cannot swallow this entry too.
  if len > 0 && last_byte(&mut file, len)? != b'\n' {
    line.insert(0, '\n');
  }
  file.write_all(line.as_bytes())?;
  file.sync_all()?;
  if len == 0 {
    // A new month file: make its directory entry durable too (unix; a no-op on Windows).
    let _ = crate::fs::fsync(&dir);
  }
  Ok(())
}

fn last_byte(file: &mut File, len: u64) -> Result<u8> {
  file.seek(SeekFrom::Start(len - 1))?;
  let mut b = [0u8; 1];
  file.read_exact(&mut b)?;
  Ok(b[0])
}

/// A line read without what a clean-up removed, which can be most of it. Every other field is there.
#[derive(Deserialize)]
struct Light {
  id: String,
  ts: i64,
  device: DeviceId,
  kind: Kind,
  path_before: Option<RelPath>,
  path_after: Option<RelPath>,
  tags_before: Option<TagSet>,
  tags_after: Option<TagSet>,
  file_hash_before: Option<String>,
  file_hash_after: Option<String>,
  #[serde(default)]
  playlists_touched: Vec<PlaylistChange>,
  #[serde(default)]
  bin: Option<BinRecord>,
  source: String,
  batch: String,
  label: String,
  committed: bool,
  #[serde(default)]
  note: Option<String>,
  #[serde(default)]
  cover: Option<String>,
}

impl From<Light> for JournalEntry {
  fn from(l: Light) -> JournalEntry {
    JournalEntry {
      id: l.id,
      ts: l.ts,
      device: l.device,
      kind: l.kind,
      path_before: l.path_before,
      path_after: l.path_after,
      tags_before: l.tags_before,
      tags_after: l.tags_after,
      file_hash_before: l.file_hash_before,
      file_hash_after: l.file_hash_after,
      playlists_touched: l.playlists_touched,
      bin: l.bin,
      source: l.source,
      batch: l.batch,
      label: l.label,
      committed: l.committed,
      note: l.note,
      removed: None,
      cover: l.cover,
    }
  }
}

/// This device's entries, folded by id, in the order they were first written (oldest first).
/// A device with no journal yet has no entries.
pub fn read_device(root: &Path, device: &DeviceId) -> Result<Vec<JournalEntry>> {
  device_entries::<JournalEntry>(root, device)
}

fn device_entries<L>(root: &Path, device: &DeviceId) -> Result<Vec<JournalEntry>>
where
  L: DeserializeOwned + Into<JournalEntry>,
{
  let dir = device_dir(root, device)?;
  let mut files = match std::fs::read_dir(&dir) {
    Ok(rd) => rd
      .map(|e| e.map(|e| e.path()))
      .collect::<std::io::Result<Vec<PathBuf>>>()?,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
    Err(e) => return Err(e.into()),
  };
  files.retain(|p| p.is_file() && p.extension().is_some_and(|x| x == "jsonl"));
  // YYYY-MM names sort chronologically.
  files.sort();
  let mut lines = Vec::new();
  for f in files {
    lines.extend(read_lines::<L>(&f)?);
  }
  Ok(fold(lines))
}

/// Every device's entries (each device folded on its own), oldest first by time.
pub fn read_all(root: &Path) -> Result<Vec<JournalEntry>> {
  all_entries::<JournalEntry>(root)
}

/// [`read_all`] without what clean-ups removed (`removed` is `None` on every entry): all that a list of
/// changes needs, read after every edit and at every start.
pub(crate) fn read_all_light(root: &Path) -> Result<Vec<JournalEntry>> {
  all_entries::<Light>(root)
}

fn all_entries<L>(root: &Path) -> Result<Vec<JournalEntry>>
where
  L: DeserializeOwned + Into<JournalEntry>,
{
  let rd = match std::fs::read_dir(journal_dir(root)) {
    Ok(rd) => rd,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
    Err(e) => return Err(e.into()),
  };
  let mut out = Vec::new();
  for entry in rd {
    let entry = entry?;
    if !entry.file_type()?.is_dir() {
      continue;
    }
    let name = entry.file_name().to_string_lossy().to_string();
    let Ok(device) = device_dir(root, &DeviceId(name.clone())).map(|_| DeviceId(name)) else {
      continue; // not a folder this module would have written
    };
    out.extend(device_entries::<L>(root, &device)?);
  }
  // Stable: entries of one device keep their order when times tie.
  out.sort_by_key(|e| e.ts);
  Ok(out)
}

/// The entries of one file. A line that does not parse is skipped: the only one the core can
/// produce is the torn tail of an append that a crash interrupted, which never committed.
fn read_lines<L>(path: &Path) -> Result<Vec<JournalEntry>>
where
  L: DeserializeOwned + Into<JournalEntry>,
{
  let mut file = BufReader::new(File::open(path)?);
  let mut line = Vec::new();
  let mut out = Vec::new();
  while file.read_until(b'\n', &mut line)? > 0 {
    if let Ok(e) = serde_json::from_slice::<L>(&line) {
      out.push(e.into());
    }
    line.clear();
  }
  Ok(out)
}

/// Last line per id wins; ids keep the position of their first line. What a clean-up removed is kept
/// from the line that has it.
fn fold(lines: Vec<JournalEntry>) -> Vec<JournalEntry> {
  let mut at: HashMap<String, usize> = HashMap::new();
  let mut out: Vec<JournalEntry> = Vec::new();
  for e in lines {
    match at.get(&e.id) {
      Some(&i) => {
        let removed = out[i].removed.take();
        out[i] = e;
        if out[i].removed.is_none() {
          out[i].removed = removed;
        }
      }
      None => {
        at.insert(e.id.clone(), out.len());
        out.push(e);
      }
    }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::ingest::Kind;
  use crate::model::{Platform, RelPath};

  fn lib(root: &Path, device: &str) -> Library {
    Library {
      root: root.to_path_buf(),
      device: DeviceId(device.into()),
      platform: Platform::Android,
    }
  }

  fn entry(l: &Library, id: &str, ts: i64, committed: bool) -> JournalEntry {
    JournalEntry {
      id: id.into(),
      ts,
      device: l.device.clone(),
      kind: Kind::Tags,
      path_before: Some(RelPath::new("a.mp3").unwrap()),
      path_after: Some(RelPath::new("a.mp3").unwrap()),
      tags_before: None,
      tags_after: None,
      file_hash_before: Some("h0".into()),
      file_hash_after: committed.then(|| "h1".to_string()),
      playlists_touched: vec![],
      bin: None,
      source: "user".into(),
      batch: "b".into(),
      label: format!("entry {id}"),
      committed,
      note: None,
      removed: None,
      cover: None,
    }
  }

  #[test]
  fn append_then_fold_last_line_wins() {
    let d = tempfile::tempdir().unwrap();
    let l = lib(d.path(), "dev-1");
    let ts = 1_761_573_600_000; // 2025-10-27
    append(&l, &entry(&l, "e1", ts, false)).unwrap();
    append(&l, &entry(&l, "e2", ts + 1, false)).unwrap();
    append(&l, &entry(&l, "e1", ts + 2, true)).unwrap();
    let file = d.path().join("_Soundhood/journal/dev-1/2025-10.jsonl");
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.ends_with('\n'));
    let got = read_device(d.path(), &l.device).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].id, "e1");
    assert!(got[0].committed, "the commit line wins");
    assert_eq!(got[0].file_hash_after.as_deref(), Some("h1"));
    assert_eq!(got[1].id, "e2");
    assert!(!got[1].committed);
  }

  /// What a clean-up removed is on its ready line only: the fold keeps it, and a reader that does not
  /// need it is not handed it.
  #[test]
  fn what_was_removed_is_kept_from_the_line_that_has_it() {
    let d = tempfile::tempdir().unwrap();
    let l = lib(d.path(), "dev-1");
    let ts = 1_761_573_600_000;
    let removed = crate::ingest::Removed {
      items: vec![],
      back: vec![crate::ingest::BackPiece::Add("QUJD".into())],
      stored: None,
    };
    let line = |committed: bool, removed: Option<crate::ingest::Removed>| JournalEntry {
      kind: Kind::Clean,
      removed,
      ..entry(&l, "e1", ts, committed)
    };
    append(&l, &line(false, None)).unwrap();
    append(&l, &line(false, Some(removed.clone()))).unwrap();
    append(&l, &line(true, None)).unwrap();
    let got = read_device(d.path(), &l.device).unwrap();
    assert_eq!(got, [line(true, Some(removed.clone()))]);
    assert_eq!(read_all(d.path()).unwrap(), got);
    assert_eq!(read_all_light(d.path()).unwrap(), [line(true, None)]);
    // A commit line that carries it too (an earlier build wrote it twice) reads the same.
    append(&l, &line(true, Some(removed.clone()))).unwrap();
    assert_eq!(read_device(d.path(), &l.device).unwrap(), got);
  }

  #[test]
  fn a_torn_last_line_is_skipped_and_does_not_swallow_the_next() {
    let d = tempfile::tempdir().unwrap();
    let l = lib(d.path(), "dev-1");
    let ts = 1_761_573_600_000;
    append(&l, &entry(&l, "e1", ts, true)).unwrap();
    let file = d.path().join("_Soundhood/journal/dev-1/2025-10.jsonl");
    let mut f = OpenOptions::new().append(true).open(&file).unwrap();
    f.write_all(b"{\"id\":\"torn\",\"ts\":1").unwrap();
    drop(f);
    append(&l, &entry(&l, "e2", ts + 1, true)).unwrap();
    let ids: Vec<String> = read_device(d.path(), &l.device)
      .unwrap()
      .into_iter()
      .map(|e| e.id)
      .collect();
    assert_eq!(ids, vec!["e1", "e2"]);
  }

  #[test]
  fn months_split_files_and_read_all_merges_devices() {
    let d = tempfile::tempdir().unwrap();
    let pc = lib(d.path(), "pc");
    let phone = lib(d.path(), "phone");
    let oct = 1_761_573_600_000; // 2025-10-27
    let nov = oct + 10 * 24 * 3600 * 1000; // 2025-11-06
    append(&pc, &entry(&pc, "p1", oct, true)).unwrap();
    append(&phone, &entry(&phone, "f1", oct + 5, true)).unwrap();
    append(&pc, &entry(&pc, "p2", nov, true)).unwrap();
    assert!(d.path().join("_Soundhood/journal/pc/2025-11.jsonl").is_file());
    let pc_ids: Vec<String> = read_device(d.path(), &pc.device)
      .unwrap()
      .into_iter()
      .map(|e| e.id)
      .collect();
    assert_eq!(pc_ids, vec!["p1", "p2"]);
    let all: Vec<String> = read_all(d.path()).unwrap().into_iter().map(|e| e.id).collect();
    assert_eq!(all, vec!["p1", "f1", "p2"]);
    assert!(read_device(d.path(), &DeviceId("nobody".into())).unwrap().is_empty());
  }

  #[test]
  fn refuses_another_devices_entry_and_unsafe_ids() {
    let d = tempfile::tempdir().unwrap();
    let l = lib(d.path(), "pc");
    let other = lib(d.path(), "phone");
    assert!(matches!(
      append(&l, &entry(&other, "x", 1, true)),
      Err(Error::Refused(_))
    ));
    let bad = lib(d.path(), "../escape");
    assert!(append(&bad, &entry(&bad, "x", 1, true)).is_err());
    assert!(!d.path().join("_Soundhood").exists());
  }
}
