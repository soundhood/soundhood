//! Which files of its folder a download brought. File times alone do not say it: a song the app itself rewrote
//! just before or during the download has a new time too. So the folder is listed before the helper starts, and a
//! download's files are the audio names that were not there then and are no older than the download (a song moved
//! in or put back meanwhile keeps its older time), and those the helper itself says it wrote (a download over a
//! name that was there). The phone's plugin has the same rule in DownloadFiles.kt, with the same [`SAYS`]; a test
//! in `tools/` holds the two lists together.

use crate::fs::is_audio_file;
use crate::model::path_key;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How yt-dlp names a file it wrote, or found there already: what stands before and after the path.
pub const SAYS: &[(&str, &str)] = &[
  ("[download] Destination: ", ""),
  ("[download] ", " has already been downloaded"),
  ("[ExtractAudio] Destination: ", ""),
  (
    "[ExtractAudio] Not converting audio ",
    "; file is already in target format m4a",
  ),
  ("[Metadata] Adding metadata to \"", "\""),
  ("[EmbedThumbnail] mutagen: Adding thumbnail to \"", "\""),
  ("[EmbedThumbnail] ffmpeg: Adding thumbnail to \"", "\""),
];

/// The name of the file a line of yt-dlp's output says was written.
pub fn written_name(line: &str) -> Option<&str> {
  let line = line.trim_end_matches(['\r', '\n']);
  let said = |(before, after): &(&str, &str)| line.strip_prefix(before)?.strip_suffix(after);
  let path = SAYS.iter().find_map(said)?;
  path.rsplit(['/', '\\']).next().filter(|name| !name.is_empty())
}

type Stamp = (u64, Option<SystemTime>);

/// One download, from before its helper starts.
#[derive(Clone, Debug)]
pub struct Claim {
  dir: PathBuf,
  /// The audio files that were there, by [`path_key`].
  before: BTreeMap<String, Stamp>,
  /// When it was listed, less a little for the steps file times come in.
  since: SystemTime,
  said: BTreeSet<String>,
}

impl Claim {
  /// Lists `dir`. To be called before the helper starts.
  pub fn begin(dir: &Path) -> std::io::Result<Claim> {
    let now = SystemTime::now();
    let before = audio_files(dir)?;
    Ok(Claim {
      dir: dir.to_path_buf(),
      before: before.into_iter().map(|(name, s)| (path_key(&name), s)).collect(),
      since: now.checked_sub(Duration::from_secs(5)).unwrap_or(now),
      said: BTreeSet::new(),
    })
  }

  /// A line the helper printed.
  pub fn line(&mut self, line: &str) {
    if let Some(name) = written_name(line) {
      self.said.insert(name.to_string());
    }
  }

  /// The download's files, oldest first (a playlist link's in the order they came).
  pub fn files(&self) -> Vec<PathBuf> {
    let mut mine: Vec<(String, Stamp)> = audio_files(&self.dir).unwrap_or_default();
    mine.retain(|(name, now)| match self.before.get(&path_key(name)) {
      None => now.1.is_none_or(|at| at >= self.since) || self.says(name, true),
      Some(was) => self.says(name, was != now),
    });
    mine.sort_by(|(a, (_, at)), (b, (_, bt))| at.cmp(bt).then_with(|| a.cmp(b)));
    mine.into_iter().map(|(name, _)| self.dir.join(name)).collect()
  }

  /// The helper named this file. It prints UTF-8 (`args::build` asks for that on the PC), so the name is whole. A name
  /// that came garbled all the same still has its plain letters: that is enough for a file that did change since.
  fn says(&self, name: &str, changed: bool) -> bool {
    let key = path_key(name);
    let plain = plain_letters(name);
    self
      .said
      .iter()
      .any(|said| path_key(said) == key || (changed && plain_letters(said) == plain))
  }
}

fn plain_letters(name: &str) -> String {
  let plain = |c: &char| (' '..='~').contains(c) && *c != '?';
  name.chars().filter(plain).collect::<String>().to_lowercase()
}

/// The audio files directly in `dir`: names, sizes and times.
fn audio_files(dir: &Path) -> std::io::Result<Vec<(String, Stamp)>> {
  let mut out = Vec::new();
  for entry in std::fs::read_dir(dir)? {
    let entry = entry?;
    let name = entry.file_name().to_string_lossy().into_owned();
    let Ok(meta) = std::fs::metadata(entry.path()) else {
      continue; // gone meanwhile
    };
    if meta.is_file() && is_audio_file(&name) {
      out.push((name, (meta.len(), meta.modified().ok())));
    }
  }
  Ok(out)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_lines_that_name_a_written_file() {
    for (line, want) in [
      (r"[download] Destination: C:\Music\Chill\A Song.m4a", Some("A Song.m4a")),
      (
        "[download] Destination: /sdcard/Music/Chill/A Song.webm\n",
        Some("A Song.webm"),
      ),
      (
        r"[download] C:\Music\Chill\A Song.m4a has already been downloaded",
        Some("A Song.m4a"),
      ),
      (
        "[ExtractAudio] Destination: /sdcard/Music/Chill/A Song.m4a",
        Some("A Song.m4a"),
      ),
      (
        r"[ExtractAudio] Not converting audio C:\Music\A; B.m4a; file is already in target format m4a",
        Some("A; B.m4a"),
      ),
      (
        "[Metadata] Adding metadata to \"/sdcard/Music/Chill/A Song.m4a\"\r",
        Some("A Song.m4a"),
      ),
      (
        r#"[EmbedThumbnail] mutagen: Adding thumbnail to "C:\Music\Chill\A Song.m4a""#,
        Some("A Song.m4a"),
      ),
      // A name in a title says nothing.
      ("[download] Downloading playlist: /Other Song.m4a", None),
      ("[MetadataParser] Changed title to: A/Other Song.m4a", None),
      ("[download] Finished downloading playlist: x", None),
      ("[info] Writing video thumbnail 1 to: /m/A Song.webp", None),
      ("[download] 100% of 3.00MiB", None),
      ("", None),
    ] {
      assert_eq!(written_name(line), want, "{line:?}");
    }
  }

  fn put(dir: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(dir.join(name), bytes).unwrap();
  }

  fn names(c: &Claim) -> Vec<String> {
    let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    c.files().into_iter().map(name).collect()
  }

  /// The review's case: songs the app rewrote right before and during the download are not the download's.
  #[test]
  fn a_song_the_app_rewrote_is_no_file_of_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    put(d, "Enriched a moment ago.m4a", b"1");
    put(d, "Undone meanwhile.m4a", b"1");
    put(d, "Old.mp3", b"1");
    let mut c = Claim::begin(d).unwrap();
    put(d, "Undone meanwhile.m4a", b"22");
    c.line(&format!("[download] Destination: {}", d.join("New.m4a").display()));
    put(d, "New.m4a", b"1");
    put(d, "New.jpg", b"1");
    put(d, "Renamed on the way.m4a", b"1"); // new, whatever the helper said
    assert_eq!(names(&c).len(), 2);
    assert!(names(&c).contains(&"New.m4a".to_string()));
    assert!(names(&c).contains(&"Renamed on the way.m4a".to_string()));
  }

  /// Moved into the folder, or put back by Undo, while the download ran: such a file keeps its older time.
  #[test]
  fn an_older_song_that_turns_up_meanwhile_is_no_file_of_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let mut c = Claim::begin(d).unwrap();
    for name in ["Moved here.m4a", "Named.m4a", "New.m4a"] {
      put(d, name, b"1");
      let f = std::fs::OpenOptions::new().write(true).open(d.join(name)).unwrap();
      if name != "New.m4a" {
        f.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
      }
    }
    c.line(&format!(
      "[ExtractAudio] Destination: {}",
      d.join("Named.m4a").display()
    ));
    assert_eq!(names(&c), ["Named.m4a", "New.m4a"]);
  }

  #[test]
  fn a_download_over_a_name_that_was_there_is_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    put(d, "Again.m4a", b"1");
    put(d, "There already.m4a", b"1");
    put(d, "Caf\u{e9}\u{ff1a} Live.m4a", b"1");
    put(d, "\u{66f2} - \u{4eba}.m4a", b"1");
    put(d, "\u{97f3} - \u{697d}.m4a", b"1");
    let mut c = Claim::begin(d).unwrap();
    assert!(c.files().is_empty());
    c.line(&format!("[download] Destination: {}", d.join("again.webm").display()));
    c.line(&format!(
      "[ExtractAudio] Destination: {}",
      d.join("Again.m4a").display()
    ));
    c.line(&format!(
      "[download] {} has already been downloaded",
      d.join("There already.m4a").display()
    ));
    put(d, "Again.m4a", b"22");
    let mut got = names(&c);
    got.sort();
    assert_eq!(got, ["Again.m4a", "There already.m4a"]);
    // What a Windows console makes of other letters: a byte that is no text, or nothing at all.
    c.line("[download] Destination: C:\\Music\\Caf\u{fffd} Live.m4a");
    c.line("[download] Destination: C:\\Music\\ - .m4a");
    assert_eq!(names(&c).len(), 2, "neither changed");
    put(d, "Caf\u{e9}\u{ff1a} Live.m4a", b"22");
    put(d, "\u{66f2} - \u{4eba}.m4a", b"22");
    let got = names(&c);
    assert_eq!(got.len(), 4);
    assert!(!got.contains(&"\u{97f3} - \u{697d}.m4a".to_string()));
  }

  /// Names in other letters, as yt-dlp prints them with `--encoding utf-8`: also one that did not change.
  #[test]
  fn a_name_in_other_letters_is_known_again() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let names_there = [
      "Caf\u{e9}\u{ff1a} Live.m4a",
      "\u{66f2} - \u{4eba}.m4a",
      "\u{97f3} - \u{697d}.m4a",
    ];
    for name in names_there {
      put(d, name, b"1");
    }
    let mut c = Claim::begin(d).unwrap();
    for name in &names_there[..2] {
      c.line(&format!(
        "[download] {} has already been downloaded",
        d.join(name).display()
      ));
    }
    let mut got = names(&c);
    got.sort();
    assert_eq!(got, &names_there[..2]);
  }

  #[test]
  fn a_playlist_link_brings_several_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let c = Claim::begin(d).unwrap();
    for (i, name) in ["C.m4a", "A.m4a", "B.m4a"].iter().enumerate() {
      put(d, name, b"1");
      let f = std::fs::OpenOptions::new().write(true).open(d.join(name)).unwrap();
      let at = SystemTime::now() - Duration::from_secs(4 - i as u64);
      f.set_modified(at).unwrap();
    }
    assert_eq!(names(&c), ["C.m4a", "A.m4a", "B.m4a"]);
    assert!(Claim::begin(&d.join("not there")).is_err());
  }
}
