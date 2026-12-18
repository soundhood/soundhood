//! "Enrich songs" through the write path: years and albums into the files, lyrics beside them, as one
//! change with one undo; what is left alone and why; files that appear or change meanwhile. Generated
//! libraries only; nothing here looks anything up.

#[path = "writepath_support.rs"]
mod support;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::tag::{ItemKey, TagExt};
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  enrich_songs, enrichments_taken_back, last_clean, last_enrich, look_at_songs, undo, EnrichOptions, EnrichReport,
  EnrichedSong, JournalEntry, Kind, NewLyrics, Op, SongChange, SongLook, SongsLook, YearWrite, ENRICH_SOURCE,
};
use soundhood_core::lyrics;
use soundhood_core::manifest;
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use support::*;

const LRC: &str = "[ti:Made Up]\n[00:01.00]One line\n[00:02.00]Another line";
const PLAIN: &str = "One line\n\nAnother line";

const SONG_CHANGED: &str = "the song changed since the lookup, so it was left alone";
const YEAR_CHANGED: &str = "the year changed since the lookup, so it was left alone";
const YEAR_THERE: &str = "it has a year already, so it was left alone";
const ALBUM_CHANGED: &str = "the album changed since the lookup, so it was left alone";
const FILE_THERE: &str = "there is a lyrics file already, so none was added";

fn look(lib: &Library) -> SongsLook {
  look_at_songs(lib, None, &|| Ok(Vec::new()), &|_, _| {}, &|| false).unwrap()
}

fn seen(lib: &Library, r: &RelPath) -> SongLook {
  let l = look_at_songs(
    lib,
    Some(std::slice::from_ref(r)),
    &|| Ok(Vec::new()),
    &|_, _| {},
    &|| false,
  )
  .unwrap();
  l.songs
    .into_iter()
    .next()
    .unwrap_or_else(|| panic!("{r}: {:?}", l.left))
}

fn set_tags(lib: &Library, r: &RelPath, changes: TagSet) {
  let op = Op::WriteTags {
    rel: r.clone(),
    changes,
  };
  let report = apply(lib, vec![op], &ApplyOptions::default());
  assert_eq!(report.applied.len(), 1, "{}", show(&report));
}

fn set_year(lib: &Library, r: &RelPath, year: &str) {
  let changes = TagSet {
    year: Some(year.into()),
    ..TagSet::default()
  };
  set_tags(lib, r, changes);
}

/// The song with neither a year nor an album.
fn bare(lib: &Library, r: &RelPath) {
  let t = tags::read(&lib.abs(r)).unwrap();
  let clear = |was: &str| (!was.is_empty()).then(String::new);
  let changes = TagSet {
    year: clear(&t.year),
    album: clear(&t.album),
    ..TagSet::default()
  };
  if !changes.is_empty() {
    set_tags(lib, r, changes);
  }
}

fn year(year: i32) -> Option<YearWrite> {
  Some(YearWrite { year, replace: false })
}

fn change(lib: &Library, r: &RelPath) -> SongChange {
  SongChange {
    seen: seen(lib, r),
    names: None,
    year: None,
    album: None,
    genre: None,
    lyrics: None,
  }
}

/// Everything a song can get.
fn full(lib: &Library, r: &RelPath) -> SongChange {
  SongChange {
    year: year(1998),
    album: Some("A Found Album".into()),
    lyrics: Some(NewLyrics::Timed(LRC.into())),
    ..change(lib, r)
  }
}

fn run(lib: &Library, songs: &[SongChange]) -> EnrichReport {
  enrich_songs(lib, songs, &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap()
}

fn reasons(r: &EnrichReport) -> Vec<&str> {
  r.report.skipped.iter().map(|s| s.reason.as_str()).collect()
}

fn mine(lib: &Library) -> Vec<JournalEntry> {
  let own = |e: &JournalEntry| e.source == ENRICH_SOURCE;
  entries(lib).into_iter().filter(own).collect()
}

/// Every file of the library that is no bookkeeping: names and bytes.
fn everything(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
  fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for e in std::fs::read_dir(dir).unwrap() {
      let p = e.unwrap().path();
      if p.file_name().is_some_and(|n| n == "_Soundhood") {
        continue;
      }
      if p.is_dir() {
        walk(&p, out);
      } else {
        out.push((p.clone(), std::fs::read(&p).unwrap()));
      }
    }
  }
  let mut out = Vec::new();
  walk(root, &mut out);
  out.sort();
  out
}

fn file_of(r: &RelPath, ext: &str) -> RelPath {
  rel(&format!("{}.{ext}", r.as_str().rsplit_once('.').unwrap().0))
}

/// One song per format, bare.
fn bare_songs(lib: &Library, report: &soundhood_core::fixtures::FixtureReport) -> Vec<RelPath> {
  let songs: Vec<RelPath> = ["m4a", "mp3", "flac", "opus", "ogg"]
    .iter()
    .map(|x| track_with_ext(report, x))
    .collect();
  for r in &songs {
    bare(lib, r);
  }
  songs
}

#[test]
fn the_look_reads_what_the_songs_say_and_writes_nothing() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let song = track_with_ext(&fixture, "m4a");
  std::fs::write(lib.abs(&file_of(&song, "LRC")), b"anything").unwrap();
  let before = everything(&lib.root);
  let steps = AtomicUsize::new(0);
  let l = look_at_songs(
    &lib,
    None,
    &|| Ok(Vec::new()),
    &|_, total| {
      assert_eq!(total, 30);
      steps.fetch_add(1, Ordering::Relaxed);
    },
    &|| false,
  )
  .unwrap();
  assert_eq!(everything(&lib.root), before);
  assert!(entries(&lib).is_empty(), "a look is not journaled");
  assert_eq!(steps.load(Ordering::Relaxed), 31);
  assert_eq!((l.songs.len(), l.stopped, l.left.len()), (30, false, 0));
  for s in &l.songs {
    let t = tags::read(&lib.abs(&s.rel)).unwrap();
    assert_eq!(
      (&s.title, &s.artist, &s.album, &s.year),
      (&t.title, &t.artist, &t.album, &t.year)
    );
    assert_eq!(s.has_lyrics, s.rel == song, "{}", s.rel);
  }
  // Lyrics in the tags count too, and so does any file in their place.
  let other = track_with_ext(&fixture, "flac");
  embed_lyrics(&lib.abs(&other), "words");
  assert!(seen(&lib, &other).has_lyrics);
  // A file that cannot be read is said, with one name.
  std::fs::write(lib.abs(&rel("broken.mp3")), b"not a song").unwrap();
  let l = look(&lib);
  assert_eq!((l.songs.len(), l.left.len(), l.left[0].files), (30, 1, 1));
  assert_eq!(l.left[0].path, "broken.mp3");
  assert!(
    look_at_songs(&lib, None, &|| Ok(Vec::new()), &|_, _| {}, &|| true)
      .unwrap()
      .stopped
  );
}

/// Lyrics into the song's own tags, with lofty directly.
fn embed_lyrics(abs: &Path, words: &str) {
  let mut file = lofty::read_from_path(abs).unwrap();
  let tag = file.primary_tag_mut().expect("a tagged fixture");
  tag.insert_text(ItemKey::Lyrics, words.to_string());
  tag.save_to_path(abs, WriteOptions::default()).unwrap();
  age(abs);
}

#[test]
fn a_run_is_one_change_in_every_format_and_one_undo_takes_it_all_back() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let tags_before: Vec<tags::TagRead> = songs.iter().map(|r| tags::read(&lib.abs(r)).unwrap()).collect();
  let names = || -> Vec<PathBuf> { everything(&lib.root).into_iter().map(|f| f.0).collect() };
  let (files_before, names_before) = (everything(&lib.root), names());
  let mut todo: Vec<SongChange> = songs.iter().map(|r| full(&lib, r)).collect();
  todo[1].lyrics = Some(NewLyrics::Plain(PLAIN.into()));
  let r = run(&lib, &todo);
  assert_eq!(
    (r.enriched.len(), r.total, r.stopped),
    (5, 5, false),
    "{}",
    show(&r.report)
  );
  assert!(r.report.skipped.is_empty() && r.report.failed.is_empty() && !r.report.aborted);
  // One row per song, whatever it got.
  assert_eq!(r.report.applied.len(), 5);
  for ((song, was), got) in songs.iter().zip(&tags_before).zip(&r.enriched) {
    let now = tags::read(&lib.abs(song)).unwrap();
    let mut want = was.clone();
    want.year = "1998".into();
    want.album = "A Found Album".into();
    assert_eq!(now, want, "{song}");
    let plain = song == &songs[1];
    let file = file_of(song, if plain { "txt" } else { "lrc" });
    assert_eq!(
      *got,
      EnrichedSong {
        path: song.to_string(),
        names: None,
        year: Some(1998),
        album: Some("A Found Album".into()),
        genre: None,
        lyrics: Some(file.file_name().into()),
      }
    );
    let words = String::from_utf8(read_bytes(&lib, &file)).unwrap();
    assert_eq!(
      words,
      if plain {
        format!("{PLAIN}\n")
      } else {
        format!("[re:lrclib.net]\n{LRC}\n")
      }
    );
    let shown = lyrics::find(&lib.root, &lib.abs(song)).unwrap().unwrap();
    assert_eq!((shown.generated, shown.lines.len()), (false, if plain { 3 } else { 2 }));
  }
  // Nothing else was touched, and no temp is left.
  let after = everything(&lib.root);
  for (path, bytes) in &files_before {
    if !songs.iter().any(|s| lib.abs(s) == *path) {
      assert!(after.contains(&(path.clone(), bytes.clone())), "{}", path.display());
    }
  }
  assert_eq!(after.len(), files_before.len() + 5);
  assert!(temps(&lib.root).is_empty());
  let all = mine(&lib);
  assert_eq!(all.len(), 10);
  assert!(all.iter().all(|e| e.committed && e.batch == r.report.batch));
  assert_eq!(all.iter().filter(|e| e.kind == Kind::Lyrics).count(), 5);
  let lines = std::fs::read_to_string(journal_file(&lib)).unwrap();
  assert!(lines.contains("\"kind\":\"lyrics\"") && lines.contains("\"source\":\"enrich\""));
  assert!(
    !lines.contains("One line"),
    "the words themselves are not in the journal"
  );

  // Again: nothing to do, nothing journaled.
  let again = run(&lib, &todo);
  assert!(again.enriched.is_empty() && again.report.applied.is_empty());
  assert_eq!(mine(&lib).iter().filter(|e| e.committed).count(), 10);

  let last = undo::last_change(&lib).unwrap().unwrap();
  assert_eq!((last.batch.as_str(), last.count), (r.report.batch.as_str(), 5));
  assert!(last.label.starts_with("Enriched ") && last.label.ends_with(" and 4 more"));
  assert_eq!(last_enrich(&lib).unwrap().unwrap().batch, r.report.batch);
  assert!(last_clean(&lib).unwrap().is_none(), "no clean-up");
  let steps = std::sync::Mutex::new(Vec::new());
  let u = undo::undo_batch_with(&lib, &r.report.batch, &|d, t| steps.lock().unwrap().push((d, t))).unwrap();
  assert_eq!(steps.lock().unwrap().last(), Some(&(10, 10)), "it says how far it is");
  assert_eq!(u.applied.len(), 10, "{}", show(&u));
  for (song, was) in songs.iter().zip(&tags_before) {
    assert_eq!(&tags::read(&lib.abs(song)).unwrap(), was, "{song}");
  }
  assert_eq!(names(), names_before, "the lyrics files are in the bin");
  assert!(undo::last_change(&lib)
    .unwrap()
    .is_none_or(|c| c.batch != r.report.batch));
  assert!(last_enrich(&lib).unwrap().is_none());
  assert!(undo::undo_batch(&lib, &r.report.batch).is_err(), "undone already");
}

fn journal_file(lib: &Library) -> PathBuf {
  let dir = lib.root.join("_Soundhood/journal").join(DEVICE);
  std::fs::read_dir(dir).unwrap().next().unwrap().unwrap().path()
}

/// A year of 1900 or older, or from the future, counts as missing; the tag keeps the format's own field.
#[test]
fn a_year_that_cannot_be_is_replaced_in_the_formats_own_field() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  for (ext, field, other) in [
    ("m4a", "\u{a9}day", ""),
    ("mp3", "TDRC", "TYER"),
    ("flac", "DATE=", "YEAR="),
    ("opus", "DATE=", "YEAR="),
    ("ogg", "DATE=", "YEAR="),
  ] {
    let song = track_with_ext(&fixture, ext);
    for not_real in ["1900", "1900-01-01", "0000", "2999"] {
      if tags::read(&lib.abs(&song)).unwrap().year != not_real {
        set_year(&lib, &song, not_real);
      }
      let c = SongChange {
        year: year(2004),
        ..change(&lib, &song)
      };
      assert_eq!(c.seen.year, not_real);
      let r = run(&lib, &[c]);
      assert_eq!(r.enriched.len(), 1, "{ext} {not_real}: {}", show(&r.report));
      assert_eq!(tags::read(&lib.abs(&song)).unwrap().year, "2004", "{ext}");
      let bytes = read_bytes(&lib, &song);
      let has = |name: &str| {
        // MP4 names the atom in Latin-1.
        let name: Vec<u8> = name.chars().map(|c| c as u8).collect();
        bytes.windows(name.len()).any(|w| w == name)
      };
      assert!(has(field), "{ext} keeps {field}");
      assert!(other.is_empty() || !has(other), "{ext} gets no {other}");
      undo::undo_batch(&lib, &r.report.batch).unwrap();
      assert_eq!(tags::read(&lib.abs(&song)).unwrap().year, not_real, "{ext}: back");
    }
  }
}

/// An ID3v2.3 tag keeps TYER, a Vorbis comment named YEAR stays YEAR.
#[test]
fn older_year_fields_stay_what_they_are() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let flac = track_with_ext(&fixture, "flac");
  let abs = lib.abs(&flac);
  let mut file = std::fs::File::open(&abs).unwrap();
  let mut parsed = FlacFile::read_from(&mut file, ParseOptions::new()).unwrap();
  drop(file);
  let comments = parsed.vorbis_comments_mut().unwrap();
  let gone: Vec<String> = comments.remove("DATE").collect();
  assert!(!gone.is_empty());
  comments.insert("YEAR".into(), "1900".into());
  comments.save_to_path(&abs, WriteOptions::default()).unwrap();
  age(&abs);
  let c = SongChange {
    year: year(2004),
    ..change(&lib, &flac)
  };
  assert_eq!(run(&lib, &[c]).enriched.len(), 1);
  let bytes = read_bytes(&lib, &flac);
  let has = |text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
  assert!(has(b"YEAR=2004") && !has(b"DATE="));
  let mut mp3 = read_bytes(&lib, &track_with_ext(&fixture, "mp3"));
  let tag = mp3_v23(b"TYER", b"1900", &mut mp3);
  let song = rel("v23.mp3");
  std::fs::write(lib.abs(&song), tag).unwrap();
  age(&lib.abs(&song));
  let c = SongChange {
    year: year(2004),
    ..change(&lib, &song)
  };
  assert_eq!(c.seen.year, "1900");
  let r = run(&lib, &[c]);
  assert_eq!(r.enriched.len(), 1, "{}", show(&r.report));
  let bytes = read_bytes(&lib, &song);
  assert_eq!(bytes[3], 3, "still ID3v2.3");
  assert!(bytes.windows(4).any(|w| w == b"TYER") && !bytes.windows(4).any(|w| w == b"TDRC"));
  assert_eq!(tags::read(&lib.abs(&song)).unwrap().year, "2004");
}

/// `mp3` with nothing but an ID3v2.3 tag of a title, an artist and one date frame in front of its audio.
fn mp3_v23(id: &[u8; 4], value: &[u8], mp3: &mut Vec<u8>) -> Vec<u8> {
  let size = |b: &[u8]| b.iter().fold(0usize, |n, x| (n << 7) | usize::from(*x));
  let audio = match mp3.starts_with(b"ID3") {
    true => mp3.split_off(10 + size(&mp3[6..10])),
    false => std::mem::take(mp3),
  };
  let mut frames = Vec::new();
  for (id, text) in [(b"TIT2", b"Song".as_slice()), (b"TPE1", b"Band"), (id, value)] {
    frames.extend_from_slice(id);
    frames.extend_from_slice(&u32::try_from(text.len() + 1).unwrap().to_be_bytes());
    frames.extend_from_slice(&[0, 0, 0]);
    frames.extend_from_slice(text);
  }
  let n = frames.len();
  let mut out = b"ID3\x03\x00\x00".to_vec();
  out.extend([21, 14, 7, 0].map(|s| ((n >> s) & 0x7f) as u8));
  out.extend(frames);
  out.extend(audio);
  out
}

#[test]
fn only_empty_fields_and_years_the_user_chose() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let song = track_with_ext(&fixture, "m4a");
  set_tags(
    &lib,
    &song,
    TagSet {
      year: Some("2010".into()),
      album: Some("Mine".into()),
      ..TagSet::default()
    },
  );
  let before = read_bytes(&lib, &song);
  let c = SongChange {
    year: year(1998),
    album: Some("Found".into()),
    ..change(&lib, &song)
  };
  let r = run(&lib, std::slice::from_ref(&c));
  assert!(r.enriched.is_empty(), "{}", show(&r.report));
  assert_eq!(reasons(&r), [YEAR_THERE, ALBUM_CHANGED]);
  assert_eq!(read_bytes(&lib, &song), before);
  assert!(mine(&lib).is_empty(), "nothing is journaled for it");
  // The year the user ticked is written, the album still is not.
  let chosen = SongChange {
    year: Some(YearWrite {
      year: 1998,
      replace: true,
    }),
    ..c
  };
  let r = run(&lib, &[chosen]);
  assert_eq!(reasons(&r), [ALBUM_CHANGED]);
  assert_eq!(r.enriched[0].year, Some(1998));
  assert_eq!(r.enriched[0].album, None);
  let now = tags::read(&lib.abs(&song)).unwrap();
  assert_eq!((now.year.as_str(), now.album.as_str()), ("1998", "Mine"));
  // A text that names no year is not "missing".
  set_year(&lib, &song, "some day");
  let c = SongChange {
    year: year(1998),
    ..change(&lib, &song)
  };
  assert_eq!(reasons(&run(&lib, &[c])), [YEAR_THERE]);
}

#[test]
fn a_field_changed_since_the_lookup_is_left_alone_and_the_rest_is_written() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let todo: Vec<SongChange> = songs.iter().map(|r| full(&lib, r)).collect();
  let set = |r: &RelPath, f: &dyn Fn(&mut TagSet)| {
    let mut changes = TagSet::default();
    f(&mut changes);
    set_tags(&lib, r, changes);
  };
  set(&songs[0], &|t| t.year = Some("1900".into())); // still no real year, but not what was seen
  set(&songs[1], &|t| t.album = Some("Mine".into()));
  set(&songs[2], &|t| t.title = Some("Another Song".into()));
  set(&songs[3], &|t| t.genre = Some("Rock".into())); // says nothing about which song it is
  std::fs::remove_file(lib.abs(&songs[4])).unwrap();
  let r = run(&lib, &todo);
  assert_eq!(reasons(&r), [YEAR_CHANGED, ALBUM_CHANGED, SONG_CHANGED]);
  assert_eq!(r.report.failed.len(), 1, "{}", show(&r.report));
  let got: Vec<(Option<i32>, bool, bool)> = r
    .enriched
    .iter()
    .map(|e| (e.year, e.album.is_some(), e.lyrics.is_some()))
    .collect();
  assert_eq!(
    got,
    [(None, true, true), (Some(1998), false, true), (Some(1998), true, true)]
  );
  assert_eq!(tags::read(&lib.abs(&songs[0])).unwrap().year, "1900");
  assert_eq!(tags::read(&lib.abs(&songs[1])).unwrap().album, "Mine");
  assert!(
    !lib.abs(&file_of(&songs[2], "lrc")).exists(),
    "the words of another song"
  );
  assert!(
    !lib.abs(&file_of(&songs[4], "lrc")).exists(),
    "no words for a song that is gone"
  );
}

#[test]
fn lyrics_never_go_over_anything() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let song = track_with_ext(&fixture, "m4a");
  let c = |words: NewLyrics| SongChange {
    lyrics: Some(words),
    ..change(&lib, &song)
  };
  let todo = [c(NewLyrics::Timed(LRC.into())), c(NewLyrics::Plain(PLAIN.into()))];
  let stem = song.file_name().rsplit_once('.').unwrap().0.to_string();
  let dir = lib.abs(&song).parent().unwrap().to_path_buf();
  for name in [
    format!("{stem}.lrc"),
    format!("{stem}.LRC"),
    format!("{}.Txt", stem.to_uppercase()),
    format!("{stem}.lyricsfile.yaml"),
  ] {
    let there = dir.join(&name);
    std::fs::write(&there, b"mine").unwrap();
    let before = everything(&lib.root);
    for c in &todo {
      let r = run(&lib, std::slice::from_ref(c));
      assert_eq!(reasons(&r), [FILE_THERE], "{name}: {}", show(&r.report));
      assert!(r.enriched.is_empty() && r.report.applied.is_empty());
    }
    assert_eq!(everything(&lib.root), before, "{name}");
    std::fs::remove_file(&there).unwrap();
  }
  let folder = dir.join(format!("{stem}.lrc"));
  std::fs::create_dir(&folder).unwrap();
  assert_eq!(reasons(&run(&lib, &todo[1..])), [FILE_THERE], "a folder of that name");
  std::fs::remove_dir(&folder).unwrap();
  assert!(mine(&lib).is_empty(), "nothing was journaled");
  // Words in the song's own tags.
  let flac = track_with_ext(&fixture, "flac");
  let looked = SongChange {
    lyrics: Some(NewLyrics::Plain(PLAIN.into())),
    ..change(&lib, &flac)
  };
  embed_lyrics(&lib.abs(&flac), "words");
  assert_eq!(
    reasons(&run(&lib, &[looked])),
    ["it has lyrics already, so none were added"]
  );
  // What the app could not show as lyrics.
  assert_eq!(
    reasons(&run(&lib, &[c(NewLyrics::Timed("no times".into()))])),
    ["the lyrics found cannot be read as lyrics, so none were added"]
  );
  assert!(temps(&lib.root).is_empty());
}

/// A song and its lyrics name that differ only in Unicode form are one name.
#[test]
fn lyrics_beside_a_name_in_another_unicode_form_count() {
  let (_d, lib, fixture) = fixture_lib(6, false);
  let bytes = read_bytes(&lib, &track_with_ext(&fixture, "m4a"));
  let song = rel("Cafe\u{301}.m4a");
  std::fs::write(lib.abs(&song), bytes).unwrap();
  age(&lib.abs(&song));
  std::fs::write(lib.abs(&rel("CAF\u{c9}.lrc")), b"mine").unwrap();
  let s = seen(&lib, &song);
  assert!(s.has_lyrics);
  let c = SongChange {
    seen: s,
    names: None,
    year: None,
    album: None,
    genre: None,
    lyrics: Some(NewLyrics::Plain(PLAIN.into())),
  };
  assert_eq!(reasons(&run(&lib, &[c])), [FILE_THERE]);
}

#[cfg(feature = "fault-injection")]
mod meanwhile {
  use super::*;
  use soundhood_core::ingest::fault;

  /// A lyrics file that arrives (from the other device, from the user) at the last moment stays.
  #[test]
  fn a_lyrics_file_that_appears_meanwhile_stays() {
    for (point, ext) in [
      ("before_replace", "lrc"),
      ("before_replace", "TXT"),
      ("before_replace", "lyricsfile.yaml"),
      // The instant only a rename that never replaces covers.
      ("before_rename", "lrc"),
    ] {
      let (_d, lib, fixture) = fixture_lib(6, false);
      let song = track_with_ext(&fixture, "m4a");
      let c = SongChange {
        lyrics: Some(NewLyrics::Timed(LRC.into())),
        ..change(&lib, &song)
      };
      let theirs = lib.abs(&file_of(&song, ext));
      let at = theirs.clone();
      fault::once_at(point, &lib.abs(&file_of(&song, "lrc")), move || {
        std::fs::write(&at, b"theirs").unwrap()
      });
      let r = run(&lib, &[c]);
      assert_eq!(reasons(&r), [FILE_THERE], "{point} {ext}: {}", show(&r.report));
      assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
      assert!(temps(&lib.root).is_empty(), "{point} {ext}");
      let e = mine(&lib).pop().unwrap();
      assert!(!e.committed && e.note.unwrap().starts_with("not applied: there is a lyrics file"));
      assert!(undo::last_change(&lib).unwrap().is_none());
    }
  }

  /// A newer version a sync client puts there while the new tags are prepared is not overwritten.
  #[test]
  fn a_song_that_changes_while_its_tags_are_prepared_is_left_as_it_is() {
    let (_d, lib, fixture) = fixture_lib(6, false);
    let song = track_with_ext(&fixture, "m4a");
    bare(&lib, &song);
    let newer = {
      let mut b = read_bytes(&lib, &song);
      b.extend_from_slice(b"newer");
      b
    };
    let c = SongChange {
      lyrics: None,
      ..full(&lib, &song)
    };
    let (abs, n) = (lib.abs(&song), newer.clone());
    fault::once_at("before_replace", &abs.clone(), move || std::fs::write(abs, n).unwrap());
    let r = run(&lib, &[c]);
    assert_eq!(reasons(&r), ["changed since, not changed"], "{}", show(&r.report));
    assert_eq!(read_bytes(&lib, &song), newer);
    assert!(r.enriched.is_empty());
  }
}

#[test]
fn the_song_that_plays_keeps_its_file_until_it_is_let_go_and_one_undo_takes_both_back() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let todo: Vec<SongChange> = songs.iter().map(|r| full(&lib, r)).collect();
  let playing = songs[2].clone();
  let opts = EnrichOptions {
    protected: vec![playing.clone()],
    batch: None,
  };
  let before = read_bytes(&lib, &playing);
  let first = enrich_songs(&lib, &todo, &opts, &|_, _| {}, &|| false).unwrap();
  assert_eq!(reasons(&first), ["playing now"]);
  assert_eq!(read_bytes(&lib, &playing), before);
  // Its lyrics are another file: they were added.
  assert_eq!(first.enriched.len(), 5);
  let rest = SongChange {
    lyrics: None,
    ..todo[2].clone()
  };
  let opts = EnrichOptions {
    protected: Vec::new(),
    batch: Some(first.report.batch.clone()),
  };
  let second = enrich_songs(&lib, &[rest], &opts, &|_, _| {}, &|| false).unwrap();
  assert_eq!(second.report.batch, first.report.batch);
  assert_eq!(second.enriched.len(), 1, "{}", show(&second.report));
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().count, 5, "songs, not files");
  let u = undo::undo_batch(&lib, &first.report.batch).unwrap();
  assert_eq!(u.applied.len(), 10, "{}", show(&u));
  // A batch that is undone, unknown or no enrichment is never gone on with.
  let edit = apply(
    &lib,
    vec![Op::WriteTags {
      rel: songs[0].clone(),
      changes: TagSet {
        genre: Some("Jazz".into()),
        ..TagSet::default()
      },
    }],
    &ApplyOptions::default(),
  );
  for id in [first.report.batch.as_str(), "no such batch", edit.batch.as_str()] {
    let opts = EnrichOptions {
      protected: Vec::new(),
      batch: Some(id.into()),
    };
    let c = SongChange {
      year: year(1998),
      ..change(&lib, &songs[0])
    };
    let r = enrich_songs(&lib, &[c], &opts, &|_, _| {}, &|| false).unwrap();
    assert_ne!(r.report.batch, id);
    undo::undo_batch(&lib, &r.report.batch).unwrap();
  }
}

#[test]
fn stopping_leaves_whole_songs_and_going_on_does_the_rest() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let todo: Vec<SongChange> = songs.iter().map(|r| full(&lib, r)).collect();
  let asked = AtomicUsize::new(0);
  let steps = std::sync::Mutex::new(Vec::new());
  let r = enrich_songs(
    &lib,
    &todo,
    &EnrichOptions::default(),
    &|d, t| steps.lock().unwrap().push((d, t)),
    &|| asked.fetch_add(1, Ordering::Relaxed) == 2,
  )
  .unwrap();
  assert!(r.stopped);
  assert_eq!(r.enriched.len(), 2, "{}", show(&r.report));
  assert_eq!(*steps.lock().unwrap(), [(0, 5), (1, 5), (2, 5)]);
  let rest = run(&lib, &todo[2..]);
  assert_eq!((rest.enriched.len(), rest.stopped), (3, false));
  // Two runs, two changes: each goes back on its own.
  for batch in [&r.report.batch, &rest.report.batch] {
    undo::undo_batch(&lib, batch).unwrap();
  }
  assert!(songs.iter().all(|s| tags::read(&lib.abs(s)).unwrap().year.is_empty()));
}

#[test]
fn read_only_fresh_and_missing_songs_are_left_with_their_reason() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let todo: Vec<SongChange> = songs.iter().take(2).map(|r| full(&lib, r)).collect();
  set_readonly(&lib.abs(&songs[0]), true);
  // Arriving right now, and not written by the app.
  let mut arriving = read_bytes(&lib, &songs[1]);
  arriving.push(0);
  std::fs::write(lib.abs(&songs[1]), arriving).unwrap();
  let r = run(&lib, &todo);
  assert_eq!(
    reasons(&r),
    [
      "read-only file",
      "changed a few seconds ago, not changed; try again in a moment"
    ]
  );
  // Lyrics are a new file: neither song has to be written for them.
  assert_eq!(r.enriched.len(), 2, "{}", show(&r.report));
  assert!(r.enriched.iter().all(|e| e.lyrics.is_some() && e.year.is_none()));
  set_readonly(&lib.abs(&songs[0]), false);
  let outside = SongChange {
    seen: SongLook {
      rel: rel("_Soundhood/x.mp3"),
      ..todo[0].seen.clone()
    },
    ..todo[0].clone()
  };
  let r = run(&lib, &[outside]);
  assert_eq!((r.report.failed.len(), r.enriched.len()), (1, 0));
  // Gone, and another song in its place: one row each, however many parts were picked.
  let changed = full(&lib, &songs[2]);
  let gone = full(&lib, &songs[3]);
  std::fs::remove_file(lib.abs(&songs[3])).unwrap();
  set_tags(
    &lib,
    &songs[2],
    TagSet {
      title: Some("Another Song".into()),
      ..TagSet::default()
    },
  );
  let r = run(&lib, &[changed, gone]);
  assert_eq!((reasons(&r), r.report.failed.len()), (vec![SONG_CHANGED], 1));
}

/// A song whose enrichment, all of it or a part, was undone: known after a restart, by folder and name.
#[test]
fn what_was_taken_back_is_remembered() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  assert!(!enrichments_taken_back(&lib).unwrap().has(&songs[0]));
  let both = run(&lib, &[full(&lib, &songs[0])]);
  let words = SongChange {
    lyrics: Some(NewLyrics::Timed(LRC.into())),
    ..change(&lib, &songs[1])
  };
  let words = run(&lib, &[words]);
  let stays = run(&lib, &[full(&lib, &songs[2])]);
  assert!(!stays.enriched.is_empty());
  assert!(!enrichments_taken_back(&lib).unwrap().has(&songs[0]), "not undone yet");
  for r in [&both, &words] {
    undo::undo_batch(&lib, &r.report.batch).unwrap();
  }
  // Another change undone says nothing about enrichments.
  set_year(&lib, &songs[3], "1999");
  let last = entries(&lib).pop().unwrap().batch;
  undo::undo_batch(&lib, &last).unwrap();
  let back = enrichments_taken_back(&lib).unwrap();
  let has: Vec<bool> = songs[..4].iter().map(|r| back.has(r)).collect();
  assert_eq!(has, [true, true, false, false]);
  let other_device = Library {
    device: soundhood_core::model::DeviceId("other".into()),
    ..lib.clone()
  };
  assert!(!enrichments_taken_back(&other_device).unwrap().has(&songs[0]));
}

#[allow(clippy::permissions_set_readonly_false)] // to let the temp dir clean up
fn set_readonly(abs: &Path, on: bool) {
  let mut p = std::fs::metadata(abs).unwrap().permissions();
  p.set_readonly(on);
  std::fs::set_permissions(abs, p).unwrap();
}

#[test]
fn the_undo_leaves_what_changed_since_and_can_be_run_again_for_the_rest() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let todo: Vec<SongChange> = songs.iter().map(|r| full(&lib, r)).collect();
  let r = run(&lib, &todo);
  // The words of one were corrected, the tags of another, a third was moved (its lyrics went with it).
  let mine = lib.abs(&file_of(&songs[0], "lrc"));
  std::fs::write(&mine, b"[00:01.00]My own words\n").unwrap();
  let set = TagSet {
    genre: Some("Jazz".into()),
    ..TagSet::default()
  };
  set_tags(&lib, &songs[1], set);
  let moved = apply(
    &lib,
    vec![Op::Move {
      rel: songs[2].clone(),
      to_folder: "Elsewhere".into(),
    }],
    &ApplyOptions::default(),
  );
  assert!(moved.failed.is_empty(), "{}", show(&moved));
  assert!(lib
    .root
    .join("Elsewhere")
    .join(file_of(&songs[2], "lrc").file_name())
    .is_file());
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 6, "{}", show(&u));
  assert_eq!(u.skipped.len(), 4);
  assert!(u.skipped.iter().all(|s| s.reason == "changed since, not undone"));
  assert_eq!(std::fs::read(&mine).unwrap(), b"[00:01.00]My own words\n");
  // Each part goes back on its own.
  assert!(tags::read(&lib.abs(&songs[0])).unwrap().year.is_empty());
  assert_eq!(tags::read(&lib.abs(&songs[1])).unwrap().year, "1998");
  assert!(!lib.abs(&file_of(&songs[1], "lrc")).exists());
  // What stood in the way is gone again: the same undo takes the rest, and only that.
  let words = format!("[re:lrclib.net]\n{LRC}\n");
  std::fs::write(&mine, words).unwrap();
  undo::undo_batch(&lib, &moved.batch).unwrap();
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 3, "{}", show(&u));
  assert_eq!(u.skipped.len(), 1);
  assert!(!mine.exists() && !lib.abs(&file_of(&songs[2], "lrc")).exists());
  // One undo more has only the edited song left, and says the same.
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!((u.applied.len(), u.skipped.len()), (0, 1));
}

#[test]
fn the_last_enrichment_is_offered_after_a_restart_and_other_changes_and_only_to_its_device() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let songs = bare_songs(&lib, &fixture);
  let r = run(&lib, &songs.iter().map(|s| full(&lib, s)).collect::<Vec<_>>());
  set_tags(
    &lib,
    &songs[0],
    TagSet {
      genre: Some("Jazz".into()),
      ..TagSet::default()
    },
  );
  let edited = std::fs::OpenOptions::new()
    .write(true)
    .open(lib.abs(&songs[0]))
    .unwrap();
  // Later than the 2 s that count as the same moment.
  edited
    .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
    .unwrap();
  drop(edited);
  let last = last_enrich(&lib).unwrap().unwrap();
  // The first song's tags changed since; its lyrics did not.
  assert_eq!((last.batch.as_str(), last.count), (r.report.batch.as_str(), 5));
  let other = Library {
    device: soundhood_core::model::DeviceId("another".into()),
    ..lib.clone()
  };
  assert!(last_enrich(&other).unwrap().is_none());
  let u = undo::undo_batch(&lib, &last.batch).unwrap();
  assert_eq!((u.applied.len(), u.skipped.len()), (9, 1), "{}", show(&u));
  assert!(last_enrich(&lib).unwrap().is_none());
}

/// The lyrics of an enriched song travel with it: a delete takes them to the bin, its undo brings both back.
#[test]
fn new_lyrics_follow_their_song() {
  let (_d, lib, fixture) = fixture_lib(6, false);
  let song = track_with_ext(&fixture, "m4a");
  let c = SongChange {
    lyrics: Some(NewLyrics::Timed(LRC.into())),
    ..change(&lib, &song)
  };
  let r = run(&lib, &[c]);
  let label = undo::last_change(&lib).unwrap().unwrap();
  assert_eq!(
    (label.label, label.count),
    (format!("Enriched {}", song.file_name()), 1)
  );
  let lrc = file_of(&song, "lrc");
  let d = apply(&lib, vec![Op::Delete { rel: song.clone() }], &ApplyOptions::default());
  assert!(!lib.abs(&lrc).exists() && d.failed.is_empty(), "{}", show(&d));
  undo::undo_batch(&lib, &d.batch).unwrap();
  assert!(lib.abs(&lrc).is_file());
  // A rename takes them along too.
  let to = rel(&format!("{}/A New Name.m4a", song.parent().unwrap()));
  let n = apply(
    &lib,
    vec![Op::Rename {
      rel: song.clone(),
      to: to.clone(),
    }],
    &ApplyOptions::default(),
  );
  assert!(lib.abs(&file_of(&to, "lrc")).is_file(), "{}", show(&n));
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.skipped.len(), 1, "it is not where it was put: {}", show(&u));
  assert!(lib.abs(&file_of(&to, "lrc")).is_file());
}

#[cfg(windows)]
#[test]
fn a_song_another_program_holds_is_skipped() {
  use std::os::windows::fs::OpenOptionsExt;
  let (_d, lib, fixture) = fixture_lib(6, false);
  let song = track_with_ext(&fixture, "m4a");
  bare(&lib, &song);
  let c = SongChange {
    lyrics: None,
    ..full(&lib, &song)
  };
  let before = read_bytes(&lib, &song);
  let held = std::fs::OpenOptions::new()
    .read(true)
    .share_mode(1) // others may read
    .open(lib.abs(&song))
    .unwrap();
  let r = run(&lib, &[c]);
  assert_eq!(reasons(&r), ["file in use"], "{}", show(&r.report));
  drop(held);
  assert_eq!(read_bytes(&lib, &song), before);
  assert!(temps(&lib.root).is_empty());
}

#[test]
fn the_report_has_the_shape_the_ui_reads_and_names_and_playlists_stay() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let song = track_with_ext(&fixture, "m4a");
  bare(&lib, &song);
  let playlists = |m: manifest::Manifest| -> Vec<(String, String)> {
    let lists = m
      .files
      .into_iter()
      .filter(|f| f.rel.as_str().starts_with("_Playlists/"));
    lists.map(|f| (f.rel.to_string(), f.blake3)).collect()
  };
  let before = playlists(manifest::build(&lib.root).unwrap());
  let r = run(&lib, &[full(&lib, &song)]);
  assert_eq!(playlists(manifest::build(&lib.root).unwrap()), before);
  let v = serde_json::to_value(&r).unwrap();
  assert_eq!(v["enriched"][0]["path"], song.as_str());
  assert_eq!(v["enriched"][0]["year"], 1998);
  assert_eq!(v["enriched"][0]["album"], "A Found Album");
  assert_eq!(v["enriched"][0]["genre"], serde_json::Value::Null);
  assert_eq!(v["enriched"][0]["lyrics"], file_of(&song, "lrc").file_name());
  assert_eq!(v["applied"][0]["label"], format!("Enriched {}", song.file_name()));
  assert_eq!(v["applied"][0]["path_after"], song.as_str());
  assert!(v["batch"].is_string() && v["stopped"] == false && v["aborted"] == false && v["total"] == 1);
}
