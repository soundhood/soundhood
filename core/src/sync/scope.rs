//! Which files sync is about: one rule for the phone's files and for Proton Drive's list.

use crate::fs::{is_audio_file, APP_DIR, PLAYLISTS_DIR, TMP_PREFIX};
use crate::ingest::companions;
use crate::model::RelPath;
use std::collections::HashSet;

/// What a file is to sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
  Song,
  /// `.lrc` and `.lyricsfile.yaml`.
  Lyrics,
  /// A `.txt`: lyrics only beside a song ([`is_lyrics_text`]).
  Text,
  Playlist,
  /// A playlist's own picture.
  Cover,
  /// Would count, but its name says a sync client could not decide between two versions: never
  /// touched, only listed for the owner.
  Clash,
  Out,
}

/// What Proton's app puts into the name of the second of two versions.
const CLASH: &str = "(# name clash";

/// Never travels, wherever it is.
fn left_out(name: &str) -> bool {
  name.starts_with(TMP_PREFIX)
    || [".part", ".partial", ".tmp"].iter().any(|end| name.ends_with(end))
    || ["desktop.ini", "thumbs.db", ".thumbnails", ".stfolder"].contains(&name)
}

/// `name` is more than just `end`.
fn named(name: &str, end: &str) -> bool {
  name.len() > end.len() && name.ends_with(end)
}

fn in_playlists(folders: &[&str], name: &str) -> Scope {
  match folders {
    [] if named(name, ".m3u8") => Scope::Playlist,
    ["_covers", ..] => Scope::Cover,
    _ => Scope::Out,
  }
}

fn in_music(name: &str) -> Scope {
  if is_audio_file(name) {
    Scope::Song
  } else if named(name, ".lrc") || named(name, ".lyricsfile.yaml") {
    Scope::Lyrics
  } else if named(name, ".txt") {
    Scope::Text
  } else {
    Scope::Out
  }
}

/// What the file at `rel` is, by its path alone. Upper and lower case count as the same.
pub fn scope(rel: &RelPath) -> Scope {
  let key = rel.key();
  let mut folders: Vec<&str> = key.split('/').collect();
  let name = folders.pop().unwrap_or_default();
  if folders.iter().any(|f| f.starts_with('.')) || left_out(name) {
    return Scope::Out;
  }
  let what = match folders.first() {
    Some(top) if top.eq_ignore_ascii_case(APP_DIR) => Scope::Out,
    Some(top) if top.eq_ignore_ascii_case(PLAYLISTS_DIR) => in_playlists(&folders[1..], name),
    _ => in_music(name),
  };
  if what != Scope::Out && key.contains(CLASH) {
    Scope::Clash
  } else {
    what
  }
}

/// What a song and its lyrics files share: the folder and the name without its ending.
pub fn stem(rel: &RelPath) -> String {
  companions::stem_key(rel)
}

/// Whether a [`Scope::Text`] file is lyrics: beside one of `songs` (their [`stem`]s, from every side).
pub fn is_lyrics_text(rel: &RelPath, songs: &HashSet<String>) -> bool {
  songs.contains(&stem(rel))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn of(path: &str) -> Scope {
    scope(&RelPath::new(path).unwrap())
  }

  #[test]
  fn songs_lyrics_playlists_and_covers() {
    for song in [
      "a.m4a",
      "Chill/Song - Artist.MP3",
      "A/B/C/x.opus",
      "Music/_Soundhood/journal/x.mp3",
      "Chill/_Playlists/x.flac",
      "Journal/x.wav",
    ] {
      assert_eq!(of(song), Scope::Song, "{song}");
    }
    for lyrics in ["a.lrc", "Chill/Song - Artist.LRC", "Chill/Song.lyricsfile.yaml"] {
      assert_eq!(of(lyrics), Scope::Lyrics, "{lyrics}");
    }
    assert_eq!(of("Chill/Song.txt"), Scope::Text);
    assert_eq!(of("_Playlists/Gym.m3u8"), Scope::Playlist);
    assert_eq!(of("_playlists/GYM.M3U8"), Scope::Playlist);
    assert_eq!(of("_Playlists/_covers/Gym.jpg"), Scope::Cover);
    assert_eq!(of("_Playlists/_covers/old/Gym.png"), Scope::Cover);
  }

  #[test]
  fn what_never_counts() {
    for out in [
      "_Soundhood/journal/0b1c/2026-12.jsonl",
      "_Soundhood/parcels/x.bin",
      "_soundhood/a.mp3",
      "_Playlists/a.mp3",
      "_Playlists/Old/Gym.m3u8",
      "Gym.m3u8",
      "_Playlists/.m3u8",
      ".trash/a.mp3",
      "Chill/.thumbnails/a.mp3",
      ".stfolder/a.lrc",
      "_Playlists/_covers/.x/a.jpg",
      "Chill/.soundhood-tmp-0123.m4a",
      "a.mp3.part",
      "a.partial",
      "a.m4a.TMP",
      "Desktop.ini",
      "Chill/Thumbs.db",
      "cover.jpg",
      "notes.yaml",
      ".lrc",
      ".txt",
      "noending",
    ] {
      assert_eq!(of(out), Scope::Out, "{out}");
    }
  }

  #[test]
  fn a_name_clash_is_only_listed_and_only_where_the_file_would_count() {
    assert_eq!(of("Chill/Song (# Name clash 2026-11-03 #).m4a"), Scope::Clash);
    assert_eq!(of("Chill (# name clash 1 #)/Song.lrc"), Scope::Clash);
    assert_eq!(of("_Playlists/Gym (# Name clash 2026 #).m3u8"), Scope::Clash);
    assert_eq!(of("Chill/cover (# Name clash 2026 #).jpg"), Scope::Out);
    assert_eq!(of("_Soundhood/x (# Name clash 2026 #).mp3"), Scope::Out);
    assert_eq!(of("Name clash - Band.m4a"), Scope::Song);
  }

  #[test]
  fn a_text_file_is_lyrics_only_beside_a_song() {
    let rel = |p: &str| RelPath::new(p).unwrap();
    let songs: HashSet<String> = [stem(&rel("Chill/Caf\u{e9} - Band.m4a"))].into();
    assert!(is_lyrics_text(&rel("Chill/Caf\u{e9} - Band.txt"), &songs));
    // Another case and another Unicode form are the same name.
    assert!(is_lyrics_text(&rel("chill/CAFE\u{301} - band.TXT"), &songs));
    assert!(!is_lyrics_text(&rel("Other/Caf\u{e9} - Band.txt"), &songs));
    assert!(!is_lyrics_text(&rel("Chill/Readme.txt"), &songs));
  }
}
