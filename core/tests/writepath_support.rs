//! Shared helpers for the write-path tests (`#[path]`-included by each `writepath_*` / `kill_*`
//! file; on its own this target has no tests). Every library is a generated fixture library in a
//! temp dir; `Platform::Android` makes deletes use the app bin, never the machine's recycle bin.
#![allow(dead_code)]

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::flac::FlacFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, Mp4File};
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::tag::TagExt;
use soundhood_core::fixtures::{self, FixtureReport, FixtureSpec};
use soundhood_core::ingest::{journal, BatchReport, JournalEntry};
use soundhood_core::model::{DeviceId, Library, Platform, RelPath};
use std::path::Path;
use std::time::{Duration, SystemTime};

pub const DEVICE: &str = "test-device";

pub fn rel(s: &str) -> RelPath {
  RelPath::new(s).unwrap()
}

pub fn lib_at(root: &Path) -> Library {
  Library {
    root: root.to_path_buf(),
    device: DeviceId(DEVICE.into()),
    platform: Platform::Android,
  }
}

/// A fixture library in a fresh temp dir: `tracks` tracks, 5 folders, 5 playlists, messy names off
/// unless asked for.
pub fn fixture_lib(tracks: usize, messy: bool) -> (tempfile::TempDir, Library, FixtureReport) {
  let dir = tempfile::tempdir().unwrap();
  let spec = FixtureSpec {
    tracks,
    folders: 5,
    playlists: 5,
    messy,
  };
  let report = fixtures::generate(dir.path(), &spec).unwrap();
  age_all(dir.path());
  let lib = lib_at(dir.path());
  (dir, lib, report)
}

/// Makes `path` look like a file the user has had for a while: its modification time an hour
/// back. The write path leaves alone a file that changed in the last 10 s (it may be mid-sync), and
/// a freshly generated fixture would be one.
pub fn age(path: &Path) {
  let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
  f.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
}

/// [`age`] for every file under `root`.
pub fn age_all(root: &Path) {
  for e in std::fs::read_dir(root).unwrap() {
    let p = e.unwrap().path();
    if p.is_dir() {
      age_all(&p);
    } else {
      age(&p);
    }
  }
}

/// The first fixture track with this extension that sits in a folder.
pub fn track_with_ext(report: &FixtureReport, ext: &str) -> RelPath {
  let t = report
    .tracks
    .iter()
    .find(|t| t.rel.ends_with(&format!(".{ext}")) && t.rel.contains('/') && t.note.is_empty())
    .unwrap_or_else(|| panic!("no plain .{ext} fixture in a folder"));
  rel(&t.rel)
}

pub fn temps(root: &Path) -> Vec<RelPath> {
  soundhood_core::fs::list_tmp_files(root).unwrap()
}

pub fn entries(lib: &Library) -> Vec<JournalEntry> {
  journal::read_device(&lib.root, &lib.device).unwrap()
}

/// One-line summary of a report for assertion messages.
pub fn show(r: &BatchReport) -> String {
  format!(
    "applied {:?} skipped {:?} failed {:?} aborted {}",
    r.applied.iter().map(|a| &a.label).collect::<Vec<_>>(),
    r.skipped.iter().map(|s| (&s.path, &s.reason)).collect::<Vec<_>>(),
    r.failed.iter().map(|f| (&f.path, &f.error)).collect::<Vec<_>>(),
    r.aborted
  )
}

pub fn read_bytes(lib: &Library, r: &RelPath) -> Vec<u8> {
  std::fs::read(lib.abs(r)).unwrap()
}

/// A text frame in Latin-1.
pub fn text(id: &[u8; 4], value: &str) -> (Vec<u8>, Vec<u8>) {
  frame(id, 0, value.as_bytes())
}

/// A text frame: its id, and its content in this encoding.
pub fn frame(id: &[u8; 4], encoding: u8, value: &[u8]) -> (Vec<u8>, Vec<u8>) {
  let mut content = vec![encoding];
  content.extend_from_slice(value);
  (id.to_vec(), content)
}

/// The audio of an MP3 of the fixture library.
pub fn audio(lib: &Library, fixture: &FixtureReport) -> Vec<u8> {
  let mut mp3 = read_bytes(lib, &track_with_ext(fixture, "mp3"));
  let size = |b: &[u8]| b.iter().fold(0usize, |n, x| (n << 7) | usize::from(*x));
  match mp3.starts_with(b"ID3") {
    true => mp3.split_off(10 + size(&mp3[6..10])),
    false => mp3,
  }
}

/// An MP3 with an ID3v2 tag of a title, an artist and `frames`, and `after` behind its audio.
pub fn mp3(major: u8, frames: &[(Vec<u8>, Vec<u8>)], audio: &[u8], after: &[u8]) -> Vec<u8> {
  let mut body = Vec::new();
  let all = [text(b"TIT2", "Song"), text(b"TPE1", "Band")];
  for (id, content) in all.iter().chain(frames) {
    let n = u32::try_from(content.len()).unwrap();
    body.extend_from_slice(id);
    if major == 4 {
      body.extend([21, 14, 7, 0].map(|s| ((n >> s) & 0x7f) as u8));
    } else {
      body.extend_from_slice(&n.to_be_bytes());
    }
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(content);
  }
  let n = body.len();
  let mut out = vec![b'I', b'D', b'3', major, 0, 0];
  out.extend([21, 14, 7, 0].map(|s| ((n >> s) & 0x7f) as u8));
  out.extend(body);
  out.extend_from_slice(audio);
  out.extend_from_slice(after);
  out
}

pub fn put(lib: &Library, name: &str, bytes: &[u8]) -> RelPath {
  let r = rel(name);
  std::fs::write(lib.abs(&r), bytes).unwrap();
  age(&lib.abs(&r));
  r
}

/// Sets the genre items of a song of the fixture library, one for each text.
pub fn set_genres(lib: &Library, r: &RelPath, texts: &[&str]) {
  let abs = lib.abs(r);
  let mut f = std::fs::File::open(&abs).unwrap();
  let o = ParseOptions::new();
  let filled = |mut c: VorbisComments| {
    let _ = c.remove("GENRE").count();
    for t in texts {
      c.push("GENRE".into(), t.to_string());
    }
    c
  };
  match abs.extension().unwrap().to_str().unwrap() {
    "flac" => {
      let c = FlacFile::read_from(&mut f, o).unwrap().remove_vorbis_comments();
      filled(c.unwrap_or_default())
        .save_to_path(&abs, WriteOptions::default())
        .unwrap();
    }
    "opus" => {
      let c = OpusFile::read_from(&mut f, o).unwrap().vorbis_comments().clone();
      filled(c).save_to_path(&abs, WriteOptions::default()).unwrap();
    }
    "ogg" => {
      let c = VorbisFile::read_from(&mut f, o).unwrap().vorbis_comments().clone();
      filled(c).save_to_path(&abs, WriteOptions::default()).unwrap();
    }
    ext => {
      assert_eq!(ext, "m4a");
      let mut ilst = Mp4File::read_from(&mut f, o).unwrap().ilst().cloned().unwrap();
      let gen = AtomIdent::Fourcc(*b"\xa9gen");
      let _ = ilst.remove(&gen).count();
      let data: Vec<AtomData> = texts.iter().map(|t| AtomData::UTF8(t.to_string())).collect();
      if let Some(atom) = Atom::from_collection(gen, data) {
        ilst.insert(atom);
      }
      ilst.save_to_path(&abs, WriteOptions::default()).unwrap();
    }
  }
  age(&abs);
}
