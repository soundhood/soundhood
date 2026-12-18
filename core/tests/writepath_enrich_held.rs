//! Years, albums and genres a file holds in a form the app does not read: an enrichment leaves them alone, and every
//! tag write that Undo could not take back exactly is refused. Files made here, nothing is looked up.

#[path = "writepath_support.rs"]
mod support;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::flac::FlacFile;
use lofty::mp4::{Atom, AtomIdent, Mp4File};
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::tag::TagExt;
use soundhood_core::fixtures::FixtureReport;
use soundhood_core::genres::GenreTag;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  enrich_songs, look_at_songs, scan_extras, undo, BatchReport, EnrichOptions, EnrichReport, GenreWrite, Op, SongChange,
  SongLook, YearWrite,
};
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags::{self, CleanKind};
use support::*;

const YEAR_HELD: &str = "the file holds a year the app cannot read whole, so it was left alone";
const ALBUM_HELD: &str = "the file holds an album the app cannot read whole, so it was left alone";
const NOT_EXACT: &str = "Undo could not put back exactly, so nothing was changed";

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

fn enrich(lib: &Library, r: &RelPath, year: bool, album: bool, replace: bool) -> EnrichReport {
  let song = SongChange {
    seen: seen(lib, r),
    names: None,
    year: year.then_some(YearWrite { year: 1998, replace }),
    album: album.then(|| "A Found Album".to_string()),
    genre: None,
    lyrics: None,
  };
  enrich_songs(lib, &[song], &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap()
}

fn skipped(r: &EnrichReport) -> Vec<&str> {
  r.report.skipped.iter().map(|s| s.reason.as_str()).collect()
}

fn utf16(text: &str) -> Vec<u8> {
  let units = text.encode_utf16().flat_map(u16::to_le_bytes);
  [0xff, 0xfe].into_iter().chain(units).collect()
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

const GENRE_HELD: &str = "the file holds a genre the app cannot put back exactly, so it was left alone";
const GENRE_THERE: &str = "it has a genre already, so it was left alone";

/// What a download of one library held, 473 characters of it, with letters outside Latin-1.
fn keywords() -> String {
  let mut text = "Some Band, Citt\u{e0} \u{6f14}\u{6b4c}, deep house mix, deep house, dj set".to_string();
  while text.len() < 460 {
    text += ", another keyword, \u{c4}nother Band";
  }
  text
}

fn give_genre(lib: &Library, r: &RelPath, genre: &str) -> EnrichReport {
  choose_genre(lib, r, genre, false)
}

fn choose_genre(lib: &Library, r: &RelPath, genre: &str, replace: bool) -> EnrichReport {
  let song = SongChange {
    seen: seen(lib, r),
    names: None,
    year: None,
    album: None,
    genre: Some(GenreWrite {
      genre: genre.into(),
      replace,
    }),
    lyrics: None,
  };
  enrich_songs(lib, &[song], &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap()
}

/// The genre items of a file as they are, nothing translated.
fn raw_genres(lib: &Library, r: &RelPath) -> Vec<String> {
  let abs = lib.abs(r);
  let mut f = std::fs::File::open(&abs).unwrap();
  let o = ParseOptions::new().implicit_conversions(false);
  let comments = |c: &VorbisComments| c.get_all("GENRE").map(str::to_string).collect();
  match abs.extension().unwrap().to_str().unwrap() {
    "flac" => FlacFile::read_from(&mut f, o)
      .unwrap()
      .vorbis_comments()
      .map(comments)
      .unwrap_or_default(),
    "opus" => comments(OpusFile::read_from(&mut f, o).unwrap().vorbis_comments()),
    "ogg" => comments(VorbisFile::read_from(&mut f, o).unwrap().vorbis_comments()),
    "m4a" => {
      let file = Mp4File::read_from(&mut f, o).unwrap();
      let atoms: Vec<&Atom> = file.ilst().into_iter().flatten().collect();
      let is = |a: &&&Atom| *a.ident() == AtomIdent::Fourcc(*b"\xa9gen") || *a.ident() == AtomIdent::Fourcc(*b"gnre");
      let data = atoms.iter().filter(is).flat_map(|a| a.data());
      data.map(|d| format!("{d:?}")).collect()
    }
    // The content of each TCON frame, its encoding aside: lofty is not asked what it thinks of it.
    _ => tcon_texts(&read_bytes(lib, r)),
  }
}

/// The text of each TCON frame of an MP3 whose frames have no flags.
fn tcon_texts(mp3: &[u8]) -> Vec<String> {
  let size = |b: &[u8], bits: u32| b.iter().fold(0usize, |n, x| (n << bits) | usize::from(*x));
  let (mut at, end) = (10, 10 + size(&mp3[6..10], 7));
  let mut out = Vec::new();
  while at + 10 <= end && mp3[at] != 0 {
    let n = size(&mp3[at + 4..at + 8], if mp3[3] == 4 { 7 } else { 8 });
    if &mp3[at..at + 4] == b"TCON" {
      let content = &mp3[at + 10..at + 10 + n];
      let units = |b: &[u8]| -> Vec<u16> { b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() };
      out.push(match content[0] {
        0 => content[1..].iter().map(|b| char::from(*b)).collect(),
        1 => String::from_utf16(&units(&content[3..])).unwrap(),
        _ => String::from_utf8(content[1..].to_vec()).unwrap(),
      });
    }
    at += 10 + n;
  }
  out
}

/// Every kind of file, and everything that counts as no genre: the new genre goes in, and Undo brings the old text
/// back to the letter. Nothing else in the file changes on the way.
#[test]
fn a_genre_goes_there_and_back_to_the_letter_in_every_kind_of_file() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let list = keywords();
  let mut songs: Vec<(RelPath, String)> = Vec::new();
  for ext in ["m4a", "flac", "opus", "ogg"] {
    let song = track_with_ext(&fixture, ext);
    for text in [
      "",
      "Music",
      "People & Blogs",
      "n/a",
      "music, Entertainment",
      list.as_str(),
    ] {
      let r = rel(&format!("{}-{}.{ext}", text.len(), ext));
      std::fs::copy(lib.abs(&song), lib.abs(&r)).unwrap();
      set_genres(
        &lib,
        &r,
        if text.is_empty() {
          &[]
        } else {
          std::slice::from_ref(&text)
        },
      );
      songs.push((r, text.to_string()));
    }
  }
  for major in [3, 4] {
    let mut frames = vec![
      ("none", vec![], String::new()),
      ("latin", vec![text(b"TCON", "Music")], "Music".into()),
      (
        "nul",
        vec![frame(b"TCON", 0, b"People & Blogs\0")],
        "People & Blogs".into(),
      ),
      ("utf16", vec![frame(b"TCON", 1, &utf16(&list))], list.clone()),
      (
        "plain",
        vec![text(b"TCON", "Some Band, Some Album, deep house mix, dj set")],
        "Some Band, Some Album, deep house mix, dj set".into(),
      ),
    ];
    if major == 4 {
      frames.push(("utf8", vec![frame(b"TCON", 3, list.as_bytes())], list.clone()));
    }
    for (name, frames, text) in frames {
      songs.push((
        put(&lib, &format!("v2{major}-{name}.mp3"), &mp3(major, &frames, &a, b"")),
        text,
      ));
    }
  }
  // What an ID3v1 tag says there when nobody chose a genre.
  for (name, code) in [("none", 255), ("other", 12)] {
    let mut v1 = id3v1("", "");
    *v1.last_mut().unwrap() = code;
    songs.push((
      put(&lib, &format!("v1-{name}.mp3"), &mp3(4, &[], &a, &v1)),
      String::new(),
    ));
  }
  for (r, text) in &songs {
    let was = tags::read(&lib.abs(r)).unwrap();
    let raw = raw_genres(&lib, r);
    let look = seen(&lib, r);
    assert_eq!(look.genre, *text, "{r}");
    assert!(look.genre_tag != GenreTag::Real && !look.genre_held, "{r}: {look:?}");
    let report = give_genre(&lib, r, "Drum & Bass and Dubstep");
    assert_eq!(report.enriched.len(), 1, "{r}: {}", show(&report.report));
    assert_eq!(report.enriched[0].genre.as_deref(), Some("Drum & Bass and Dubstep"));
    let now = tags::read(&lib.abs(r)).unwrap();
    assert_eq!(now.genres, ["Drum & Bass and Dubstep"], "{r}");
    let mut same = now.clone();
    (same.genre, same.genres, same.bitrate) = (was.genre.clone(), was.genres.clone(), was.bitrate);
    assert_eq!(same, was, "{r}: nothing else");
    // Now it has one.
    assert_eq!(seen(&lib, r).genre_tag, GenreTag::Real, "{r}");
    let back = undo::undo_batch(&lib, &report.report.batch).unwrap();
    assert!(
      back.skipped.is_empty() && back.failed.is_empty(),
      "{r}: {}",
      show(&back)
    );
    let mut after = tags::read(&lib.abs(r)).unwrap();
    after.bitrate = was.bitrate;
    assert_eq!(after, was, "{r}");
    let trimmed =
      |list: Vec<String>| -> Vec<String> { list.iter().map(|t| t.trim_end_matches('\0').to_string()).collect() };
    assert_eq!(trimmed(raw_genres(&lib, r)), trimmed(raw), "{r}");
  }
  assert!(songs.len() >= 37 && temps(&lib.root).is_empty());
}

/// Where Undo could not bring the old text back, the song is left as it is, byte for byte, with the reason.
#[test]
fn a_genre_undo_could_not_bring_back_stays_byte_for_byte() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let many = ["Some Band", "Some Album", "dj set"];
  let mut songs: Vec<RelPath> = Vec::new();
  // A list of keywords with a value for each, and spaces around a word for "no genre".
  for ext in ["m4a", "flac", "opus", "ogg"] {
    for (name, texts) in [
      ("many", &many[..]),
      ("spaces", &[" Music  "][..]),
      ("two", &["Music", "Entertainment"][..]),
    ] {
      let r = rel(&format!("{name}.{ext}"));
      std::fs::copy(lib.abs(&track_with_ext(&fixture, ext)), lib.abs(&r)).unwrap();
      set_genres(&lib, &r, texts);
      songs.push(r);
    }
  }
  let m4a = {
    let r = rel("type.m4a");
    std::fs::copy(lib.abs(&track_with_ext(&fixture, "m4a")), lib.abs(&r)).unwrap();
    set_genres(&lib, &r, &["Music"]);
    read_bytes(&lib, &r)
  };
  let both = [text(b"TCON", "Some Band"), text(b"TCON", "Some Album, dj set, b, c")];
  for (name, bytes) in [
    ("type.m4a", with_data_type(m4a, b"\xa9gen", 0)),
    (
      "v24-many.mp3",
      mp3(4, &[text(b"TCON", "Some Band\0Some Album\0dj set")], &a, b""),
    ),
    ("v24-two.mp3", mp3(4, &both, &a, b"")),
    ("v23-two.mp3", mp3(3, &both, &a, b"")),
    (
      "v24-brackets.mp3",
      mp3(4, &[text(b"TCON", "(Official) Some Band, b, c, d")], &a, b""),
    ),
    (
      "v23-brackets.mp3",
      mp3(3, &[text(b"TCON", "(Official) Some Band, b, c, d")], &a, b""),
    ),
    ("v24-spaces.mp3", mp3(4, &[text(b"TCON", "Music ")], &a, b"")),
    ("v1.mp3", {
      let mut v1 = id3v1("", "");
      *v1.last_mut().unwrap() = 17;
      mp3(4, &[text(b"TCON", "Music")], &a, &v1)
    }),
    ("ape.mp3", mp3(4, &[], &a, &ape_tag(&[("Genre", "Jazz")]))),
  ] {
    songs.push(put(&lib, name, &bytes));
  }
  for r in &songs {
    let bytes = read_bytes(&lib, r);
    let look = seen(&lib, r);
    assert!(look.genre_held && !look.year_held, "{r}: {look:?}");
    let report = give_genre(&lib, r, "Rock");
    assert!(report.enriched.is_empty(), "{r}: {}", show(&report.report));
    assert_eq!(skipped(&report), [GENRE_HELD], "{r}");
    assert!(read_bytes(&lib, r) == bytes, "{r}");
    // Nor does any other tag edit.
    let edit = TagSet {
      genre: Some("Rock".into()),
      ..TagSet::default()
    };
    if !matches!(r.as_str(), "v1.mp3" | "ape.mp3") {
      let report = set(&lib, r, edit);
      assert!(
        report.applied.is_empty() && report.skipped.len() == 1,
        "{r}: {}",
        show(&report)
      );
      assert!(read_bytes(&lib, r) == bytes, "{r}");
    }
  }
  assert!(songs.len() >= 21 && temps(&lib.root).is_empty());
}

/// A real genre is never written over, however it is stored.
#[test]
fn a_real_genre_stays_byte_for_byte() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let mut songs: Vec<RelPath> = Vec::new();
  for ext in ["m4a", "flac", "opus", "ogg"] {
    for (n, texts) in [&["Jazz"][..], &["Rock", "Jazz"], &["Music", "Jazz"], &["Dungeon Swing"]]
      .iter()
      .enumerate()
    {
      let r = rel(&format!("{n}.{ext}"));
      std::fs::copy(lib.abs(&track_with_ext(&fixture, ext)), lib.abs(&r)).unwrap();
      set_genres(&lib, &r, texts);
      songs.push(r);
    }
  }
  for (n, value) in ["17", "(17)", "(4)Eurodisco", "Rock", "Rock/Pop", "Music, Jazz"]
    .iter()
    .enumerate()
  {
    for major in [3, 4] {
      songs.push(put(
        &lib,
        &format!("{major}-{n}.mp3"),
        &mp3(major, &[text(b"TCON", value)], &a, b""),
      ));
    }
  }
  for r in &songs {
    let bytes = read_bytes(&lib, r);
    assert_eq!(seen(&lib, r).genre_tag, GenreTag::Real, "{r}");
    let report = choose_genre(&lib, r, "Rock", true);
    assert!(report.enriched.is_empty(), "{r}: {}", show(&report.report));
    assert!(
      [GENRE_THERE, GENRE_HELD].contains(&skipped(&report)[0]),
      "{r}: {}",
      show(&report.report)
    );
    assert!(read_bytes(&lib, r) == bytes, "{r}");
  }
}

/// Names with brackets and lists somebody made are genres: no lookup writes over them and no clean-up takes them out.
#[test]
fn a_shops_names_and_somebodys_own_list_are_no_keywords() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let mut songs: Vec<RelPath> = Vec::new();
  for (n, value) in [
    "Techno (Raw / Deep / Hypnotic)",
    "Electro (Classic / Detroit / Modern)",
    "Jazz; Bebop; Hard Bop; Saxophone; Blue Note; 1957",
    "Electronic, Ambient, Berlin School, 1970s, Synth, Kosmische",
    "Opera; Aria; Verdi; La Traviata",
    "Classical; Piano; Solo Piano; Chopin; Nocturnes",
    "Hip-Hop; Italian; Underground; Roma",
  ]
  .iter()
  .enumerate()
  {
    for ext in ["m4a", "flac", "opus", "ogg"] {
      let r = rel(&format!("{n}.{ext}"));
      std::fs::copy(lib.abs(&track_with_ext(&fixture, ext)), lib.abs(&r)).unwrap();
      set_genres(&lib, &r, &[value]);
      songs.push(r);
    }
    for major in [3, 4] {
      let bytes = mp3(major, &[text(b"TCON", value)], &a, b"");
      songs.push(put(&lib, &format!("{major}-{n}.mp3"), &bytes));
    }
  }
  for r in &songs {
    let bytes = read_bytes(&lib, r);
    assert_eq!(seen(&lib, r).genre_tag, GenreTag::Real, "{r}");
    let report = choose_genre(&lib, r, "Rock", true);
    assert!(report.enriched.is_empty(), "{r}: {}", show(&report.report));
    assert_eq!(skipped(&report), [GENRE_THERE], "{r}");
    assert!(read_bytes(&lib, r) == bytes, "{r}");
    let extras = tags::extras(&lib.abs(r)).unwrap().extras;
    assert!(
      extras
        .iter()
        .all(|x| !matches!(x.kind, CleanKind::KeywordGenre | CleanKind::VideoGenre)),
      "{r}: {extras:?}"
    );
  }
  let scan = scan_extras(&lib, &|_, _| {}, &|| false).unwrap();
  let keywords = scan.kinds.iter().find(|k| k.kind == CleanKind::KeywordGenre).unwrap();
  assert_eq!(keywords.files, 1, "the fixture's own");
}

/// A text that is no genre makes room only when the user chose it, and Undo brings it back to the letter.
#[test]
fn an_unclear_text_goes_only_when_the_user_says_so() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let mut songs: Vec<RelPath> = Vec::new();
  for (n, value) in ["dj set", "Other", "Live", "Some Place, Some Club"].iter().enumerate() {
    for ext in ["m4a", "flac", "opus", "ogg"] {
      let r = rel(&format!("{n}.{ext}"));
      std::fs::copy(lib.abs(&track_with_ext(&fixture, ext)), lib.abs(&r)).unwrap();
      set_genres(&lib, &r, &[value]);
      songs.push(r);
    }
    for major in [3, 4] {
      let bytes = mp3(major, &[text(b"TCON", value)], &a, b"");
      songs.push(put(&lib, &format!("{major}-{n}.mp3"), &bytes));
    }
  }
  for r in &songs {
    let bytes = read_bytes(&lib, r);
    let was = raw_genres(&lib, r);
    let look = seen(&lib, r);
    assert_eq!(look.genre_tag, GenreTag::Unclear, "{r}");
    assert_eq!(skipped(&give_genre(&lib, r, "Rock")), [GENRE_THERE], "{r}");
    assert!(read_bytes(&lib, r) == bytes, "{r}");
    let report = choose_genre(&lib, r, "Rock", true);
    assert_eq!(report.enriched.len(), 1, "{r}: {}", show(&report.report));
    let back = undo::undo_batch(&lib, &report.report.batch).unwrap();
    assert!(
      back.skipped.is_empty() && back.failed.is_empty(),
      "{r}: {}",
      show(&back)
    );
    assert_eq!(seen(&lib, r).genre, look.genre, "{r}");
    assert_eq!(raw_genres(&lib, r), was, "{r}");
  }
  // A number is nothing Undo could bring back.
  for major in [3, 4] {
    let r = put(
      &lib,
      &format!("{major}-code.mp3"),
      &mp3(major, &[text(b"TCON", "12")], &a, b""),
    );
    assert!(seen(&lib, &r).genre_held, "{r}");
    assert_eq!(skipped(&choose_genre(&lib, &r, "Rock", true)), [GENRE_HELD]);
  }
}

/// Only the app's own genres are ever written, and the rest of a song's change does not wait for one that is held.
#[test]
fn a_genre_that_cannot_be_written_stops_nothing_else() {
  let (_d, lib, fixture) = fixture_lib(30, true);
  let a = audio(&lib, &fixture);
  let bytes = mp3(4, &[text(b"TCON", "a\0b\0c\0d")], &a, b"");
  let r = put(&lib, "held.mp3", &bytes);
  for genre in ["Thrash Metal", "Rock; Pop", "", "Music"] {
    let free = put(&lib, "free.mp3", &mp3(4, &[], &a, b""));
    assert!(give_genre(&lib, &free, genre).enriched.is_empty(), "{genre:?}");
  }
  let song = SongChange {
    seen: seen(&lib, &r),
    names: None,
    year: Some(YearWrite {
      year: 1998,
      replace: false,
    }),
    album: Some("A Found Album".into()),
    genre: Some(GenreWrite {
      genre: "Rock".into(),
      replace: true,
    }),
    lyrics: None,
  };
  let report = enrich_songs(&lib, &[song], &EnrichOptions::default(), &|_, _| {}, &|| false).unwrap();
  let got = &report.enriched[0];
  assert_eq!(
    (got.year, got.album.as_deref(), &got.genre),
    (Some(1998), Some("A Found Album"), &None)
  );
  assert_eq!(skipped(&report), [GENRE_HELD]);
  assert_eq!(tags::read(&lib.abs(&r)).unwrap().genres, ["a", "b", "c", "d"]);
}
