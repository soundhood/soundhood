//! Years and albums a file holds in a form the app does not read: an enrichment leaves them alone, and every tag
//! write that Undo could not take back exactly is refused. Files made here, nothing is looked up.

#[path = "writepath_support.rs"]
mod support;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::flac::FlacFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::tag::TagExt;
use soundhood_core::fixtures::FixtureReport;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  enrich_songs, look_at_songs, undo, BatchReport, EnrichOptions, EnrichReport, Op, SongChange, SongLook, YearWrite,
};
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags;
use support::*;

const YEAR_HELD: &str = "the file holds a year the app cannot read whole, so it was left alone";
const ALBUM_HELD: &str = "the file holds an album the app cannot read whole, so it was left alone";
const NOT_EXACT: &str = "Undo could not put back exactly, so nothing was changed";

fn seen(lib: &Library, r: &RelPath) -> SongLook {
  let l = look_at_songs(lib, Some(std::slice::from_ref(r)), &|_, _| {}, &|| false).unwrap();
  l.songs
    .into_iter()
    .next()
    .unwrap_or_else(|| panic!("{r}: {:?}", l.left))
}

fn enrich(lib: &Library, r: &RelPath, year: bool, album: bool, replace: bool) -> EnrichReport {
  let song = SongChange {
    seen: seen(lib, r),
    year: year.then_some(YearWrite { year: 1998, replace }),
    album: album.then(|| "A Found Album".to_string()),
    lyrics: None,
  };
  enrich_songs(lib, &[song], &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap()
}

fn skipped(r: &EnrichReport) -> Vec<&str> {
  r.report.skipped.iter().map(|s| s.reason.as_str()).collect()
}

/// A text frame in Latin-1.
fn text(id: &[u8; 4], value: &str) -> (Vec<u8>, Vec<u8>) {
  frame(id, 0, value.as_bytes())
}

/// A text frame: its id, and its content in this encoding.
fn frame(id: &[u8; 4], encoding: u8, value: &[u8]) -> (Vec<u8>, Vec<u8>) {
  let mut content = vec![encoding];
  content.extend_from_slice(value);
  (id.to_vec(), content)
}

fn utf16(text: &str) -> Vec<u8> {
  let units = text.encode_utf16().flat_map(u16::to_le_bytes);
  [0xff, 0xfe].into_iter().chain(units).collect()
}

/// The audio of an MP3 of the fixture library.
fn audio(lib: &Library, fixture: &FixtureReport) -> Vec<u8> {
  let mut mp3 = read_bytes(lib, &track_with_ext(fixture, "mp3"));
  let size = |b: &[u8]| b.iter().fold(0usize, |n, x| (n << 7) | usize::from(*x));
  match mp3.starts_with(b"ID3") {
    true => mp3.split_off(10 + size(&mp3[6..10])),
    false => mp3,
  }
}

/// An MP3 with an ID3v2 tag of a title, an artist and `frames`, and `after` behind its audio.
fn mp3(major: u8, frames: &[(Vec<u8>, Vec<u8>)], audio: &[u8], after: &[u8]) -> Vec<u8> {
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

fn put(lib: &Library, name: &str, bytes: &[u8]) -> RelPath {
  let r = rel(name);
  std::fs::write(lib.abs(&r), bytes).unwrap();
  age(&lib.abs(&r));
  r
}

/// The bytes of an m4a with the data type of the atom `kind` changed to `code`.
fn with_data_type(mut m4a: Vec<u8>, kind: &[u8; 4], code: u8) -> Vec<u8> {
  let at = m4a.windows(4).position(|w| w == kind).expect("the atom");
  assert_eq!(&m4a[at + 8..at + 12], b"data");
  m4a[at + 15] = code;
  m4a
}

/// An APEv2 tag (footer only) of these items.
fn ape_tag(items: &[(&str, &str)]) -> Vec<u8> {
  let mut body = Vec::new();
  for (k, v) in items {
    body.extend_from_slice(&u32::try_from(v.len()).unwrap().to_le_bytes());
    body.extend_from_slice(&[0; 4]);
    body.extend_from_slice(k.as_bytes());
    body.push(0);
    body.extend_from_slice(v.as_bytes());
  }
  let mut out = body.clone();
  out.extend_from_slice(b"APETAGEX");
  out.extend_from_slice(&2000u32.to_le_bytes());
  out.extend_from_slice(&u32::try_from(body.len() + 32).unwrap().to_le_bytes());
  out.extend_from_slice(&u32::try_from(items.len()).unwrap().to_le_bytes());
  out.extend_from_slice(&[0; 12]);
  out
}

fn id3v1(album: &str, year: &str) -> Vec<u8> {
  let mut out = b"TAG".to_vec();
  for (s, n) in [("Song", 30), ("Band", 30), (album, 30), (year, 4), ("", 30)] {
    let mut field = s.as_bytes().to_vec();
    field.resize(n, 0);
    out.extend(field);
  }
  out.push(255);
  out
}

/// Every file here holds a year; the app reads none, or only one of several.
fn held_years(lib: &Library, fixture: &FixtureReport) -> Vec<(&'static str, Vec<u8>)> {
  let a = audio(lib, fixture);
  let m4a = read_bytes(lib, &track_with_ext(fixture, "m4a"));
  vec![
    ("v24-tyer.mp3", mp3(4, &[text(b"TYER", "2004")], &a, b"")),
    ("v23-tyer-date.mp3", mp3(3, &[text(b"TYER", "2019-03-01")], &a, b"")),
    ("v23-tyer-8.mp3", mp3(3, &[text(b"TYER", "20190301")], &a, b"")),
    ("v23-tyer-month.mp3", mp3(3, &[text(b"TYER", "2019-03")], &a, b"")),
    (
      "v23-bad-tdat.mp3",
      mp3(3, &[text(b"TYER", "2004"), text(b"TDAT", "1399")], &a, b""),
    ),
    ("v24-bad-tdrc.mp3", mp3(4, &[text(b"TDRC", "2004-13-01")], &a, b"")),
    (
      "v24-both.mp3",
      mp3(4, &[text(b"TDRC", "1900"), text(b"TYER", "2004")], &a, b""),
    ),
    (
      "v23-both.mp3",
      mp3(3, &[text(b"TYER", "1900"), text(b"TDRC", "2004")], &a, b""),
    ),
    // Read as 2004-03-01, which is what Undo would write.
    ("v24-8.mp3", mp3(4, &[text(b"TDRC", "20040301")], &a, b"")),
    ("ape.mp3", mp3(4, &[], &a, &ape_tag(&[("Year", "2004")]))),
    ("id3v1.mp3", mp3(4, &[], &a, &id3v1("", "2004"))),
    ("day.m4a", with_data_type(m4a, b"\xa9day", 0)),
  ]
}

/// The report's worst case: nothing is skipped, the year is replaced, Undo says it worked and the year is gone.
#[test]
fn a_year_the_app_cannot_read_stays_byte_for_byte() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let mut wrong = Vec::new();
  for (name, bytes) in held_years(&lib, &fixture) {
    let r = put(&lib, name, &bytes);
    if !seen(&lib, &r).year_held {
      wrong.push(format!("{r}: not said by the look"));
    }
    for replace in [false, true] {
      let report = enrich(&lib, &r, true, false, replace);
      if read_bytes(&lib, &r) != bytes || skipped(&report) != [YEAR_HELD] {
        undo::undo_batch(&lib, &report.report.batch).ok();
        let now = tags::read(&lib.abs(&r)).unwrap().year;
        wrong.push(format!("{r}: {}, after Undo {now:?}", show(&report.report)));
        break;
      }
    }
  }
  assert!(wrong.is_empty(), "{wrong:#?}");
}

/// FLAC, Opus and Ogg Vorbis: two dates, of which the app reads the one that cannot be; a date of spaces is none.
#[test]
fn vorbis_comments_are_held_the_same_way() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  for ext in ["flac", "opus", "ogg"] {
    let song = track_with_ext(&fixture, ext);
    let abs = lib.abs(&song);
    let comments = || -> VorbisComments {
      let mut f = std::fs::File::open(&abs).unwrap();
      let o = ParseOptions::new();
      match ext {
        "flac" => FlacFile::read_from(&mut f, o)
          .unwrap()
          .remove_vorbis_comments()
          .unwrap(),
        "opus" => OpusFile::read_from(&mut f, o).unwrap().vorbis_comments().clone(),
        _ => VorbisFile::read_from(&mut f, o).unwrap().vorbis_comments().clone(),
      }
    };
    let with = |dates: &[(&str, &str)]| {
      let mut c = comments();
      for key in ["DATE", "YEAR"] {
        let _ = c.remove(key).count();
      }
      for (k, v) in dates {
        c.push(k.to_string(), v.to_string());
      }
      c.save_to_path(&abs, WriteOptions::default()).unwrap();
      age(&abs);
    };
    with(&[("DATE", "1900"), ("YEAR", "2004")]);
    let bytes = read_bytes(&lib, &song);
    let look = seen(&lib, &song);
    assert!(look.year == "1900" && look.year_held, "{song}: {look:?}");
    assert_eq!(skipped(&enrich(&lib, &song, true, false, false)), [YEAR_HELD], "{song}");
    assert!(read_bytes(&lib, &song) == bytes, "{song}");
    with(&[("YEAR", "1900")]);
    let r = enrich(&lib, &song, true, false, false);
    assert_eq!(r.enriched.len(), 1, "{song}: {}", show(&r.report));
    undo::undo_batch(&lib, &r.report.batch).unwrap();
    let back: Vec<String> = comments().get_all("YEAR").map(str::to_string).collect();
    assert_eq!(back, ["1900"], "{song}");
  }
}

#[test]
fn an_album_the_app_cannot_read_stays_byte_for_byte() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let m4a = read_bytes(&lib, &track_with_ext(&fixture, "m4a"));
  for (name, bytes) in [
    ("alb.m4a", with_data_type(m4a, b"\xa9alb", 0)),
    ("ape.mp3", mp3(4, &[], &a, &ape_tag(&[("Album", "Theirs")]))),
    ("id3v1.mp3", mp3(3, &[], &a, &id3v1("Theirs", ""))),
  ] {
    let r = put(&lib, name, &bytes);
    assert!(seen(&lib, &r).album_held, "{r}");
    let report = enrich(&lib, &r, false, true, false);
    assert!(report.enriched.is_empty(), "{r}: {}", show(&report.report));
    assert!(read_bytes(&lib, &r) == bytes, "{r}");
    assert_eq!(skipped(&report), [ALBUM_HELD], "{r}");
  }
}

/// What the app reads whole is written, and one Undo brings it back.
#[test]
fn a_year_the_app_reads_whole_still_goes_there_and_back() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  for (name, bytes) in [
    ("v24-none.mp3", mp3(4, &[], &a, b"")),
    ("v24-1900.mp3", mp3(4, &[text(b"TDRC", "1900")], &a, b"")),
    ("v24-utf16.mp3", mp3(4, &[frame(b"TDRC", 1, &utf16("1900"))], &a, b"")),
    ("v24-nul.mp3", mp3(4, &[frame(b"TDRC", 0, b"1900\0")], &a, b"")),
    ("v23-1900.mp3", mp3(3, &[text(b"TYER", "1900")], &a, b"")),
    (
      "v23-date.mp3",
      mp3(3, &[text(b"TDAT", "0103"), text(b"TYER", "1900")], &a, b""),
    ),
    // Nothing is lost with an item that says nothing.
    ("v23-blank.mp3", mp3(3, &[text(b"TYER", "")], &a, b"")),
    // Nor with another tag's year that cannot be one.
    ("v1-zero.mp3", mp3(4, &[], &a, &id3v1("", "0"))),
  ] {
    let r = put(&lib, name, &bytes);
    let was = tags::read(&lib.abs(&r)).unwrap().year;
    let look = seen(&lib, &r);
    assert!(!look.year_held && !look.album_held, "{r}");
    let report = enrich(&lib, &r, true, true, false);
    assert_eq!(report.enriched.len(), 1, "{r}: {}", show(&report.report));
    assert_eq!(tags::read(&lib.abs(&r)).unwrap().year, "1998", "{r}");
    let back = undo::undo_batch(&lib, &report.report.batch).unwrap();
    assert!(
      back.skipped.is_empty() && back.failed.is_empty(),
      "{r}: {}",
      show(&back)
    );
    assert_eq!(tags::read(&lib.abs(&r)).unwrap().year, was, "{r}");
  }
}

fn set(lib: &Library, r: &RelPath, changes: TagSet) -> BatchReport {
  let op = Op::WriteTags {
    rel: r.clone(),
    changes,
  };
  apply(lib, vec![op], &ApplyOptions::default())
}

/// The net under every tag write: an edit of a field whose old value Undo could not bring back changes nothing.
#[test]
fn an_edit_undo_could_not_take_back_is_refused() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let m4a = read_bytes(&lib, &track_with_ext(&fixture, "m4a"));
  let year = || TagSet {
    year: Some("1998".into()),
    ..TagSet::default()
  };
  let title = || TagSet {
    title: Some("Another".into()),
    ..TagSet::default()
  };
  let artist = || TagSet {
    artist: Some("Another".into()),
    ..TagSet::default()
  };
  for (name, bytes, changes) in [
    ("tyer.mp3", mp3(4, &[text(b"TYER", "2004")], &a, b""), year()),
    (
      "both.mp3",
      mp3(4, &[text(b"TDRC", "1900"), text(b"TYER", "2004")], &a, b""),
      year(),
    ),
    ("day.m4a", with_data_type(m4a.clone(), b"\xa9day", 0), year()),
    ("nam.m4a", with_data_type(m4a.clone(), b"\xa9nam", 0), title()),
    ("art.m4a", with_data_type(m4a, b"\xa9ART", 0), artist()),
  ] {
    let r = put(&lib, name, &bytes);
    let report = set(&lib, &r, changes);
    assert!(report.applied.is_empty(), "{r}: {}", show(&report));
    assert_eq!(report.skipped.len(), 1, "{r}: {}", show(&report));
    assert!(report.skipped[0].reason.contains(NOT_EXACT), "{r}: {}", show(&report));
    assert!(read_bytes(&lib, &r) == bytes, "{r}");
  }
  assert!(temps(&lib.root).is_empty());
}

/// Every song of the generated library, and the ways ordinary programs write text, take every edit and its undo.
#[test]
fn ordinary_files_take_every_edit_and_give_it_back() {
  let (_d, lib, fixture) = fixture_lib(60, true);
  let a = audio(&lib, &fixture);
  let utf16be: Vec<u8> = [0xfe, 0xff]
    .into_iter()
    .chain("S\u{f6}n".encode_utf16().flat_map(u16::to_be_bytes))
    .collect();
  let mut songs: Vec<RelPath> = fixture.tracks.iter().map(|t| rel(&t.rel)).collect();
  for (name, frames) in [
    ("latin.mp3", vec![text(b"TALB", "Album"), text(b"TPE2", "Band")]),
    ("utf16.mp3", vec![frame(b"TALB", 1, &utf16("\u{c4}lbum\0"))]),
    ("utf16be.mp3", vec![frame(b"TALB", 1, &utf16be)]),
    ("spaces.mp3", vec![frame(b"TPE2", 0, b"Band  \0")]),
    ("utf8.mp3", vec![frame(b"TALB", 3, "\u{c4}lbum".as_bytes())]),
    // A slash is a letter of the name here, whatever ID3v2.3 says about it.
    ("slash.mp3", vec![text(b"TPE2", "AC/DC"), text(b"TALB", "Live / Dead")]),
    ("numbers.mp3", vec![text(b"TALB", "1984"), text(b"TRCK", "1/2")]),
  ] {
    for major in [3, 4] {
      if major == 3 && name == "utf8.mp3" {
        continue;
      }
      songs.push(put(&lib, &format!("{major}-{name}"), &mp3(major, &frames, &a, b"")));
    }
  }
  let mut refused = Vec::new();
  let mut edited = 0;
  for r in &songs {
    let Ok(before) = tags::read(&lib.abs(r)) else { continue };
    let edits = TagSet {
      title: Some("Another Title".into()),
      artist: Some("Another Artist".into()),
      album: Some("Another Album".into()),
      album_artist: Some("Another Band".into()),
      year: Some("1998".into()),
      ..TagSet::default()
    };
    let report = set(&lib, r, edits);
    if report.applied.is_empty() {
      refused.push(format!("{r}: {}", show(&report)));
      continue;
    }
    edited += 1;
    undo::undo_batch(&lib, &report.batch).unwrap();
    let mut after = tags::read(&lib.abs(r)).unwrap();
    after.bitrate = before.bitrate; // measured from the file's size
    assert_eq!(after, before, "{r}");
  }
  let expected = |line: &String| line.contains("read-only");
  let odd: Vec<&String> = refused.iter().filter(|l| !expected(l)).collect();
  assert!(odd.is_empty() && edited >= 60, "{edited} {odd:#?}");
}
