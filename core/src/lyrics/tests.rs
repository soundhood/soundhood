//! The LRC reader on good, odd and broken text, and which source wins for a song on disk.

use super::lrc::{parse, parse_bytes};
use super::*;
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::{ItemKey, Tag, TagExt};
use std::path::PathBuf;

/// The lines as "seconds|text" ("|text" for plain ones).
fn shown(l: &Lyrics) -> Vec<String> {
  l.lines
    .iter()
    .map(|x| match x.time {
      Some(t) => format!("{t}|{}", x.text),
      None => format!("|{}", x.text),
    })
    .collect()
}

fn lines(text: &str) -> Vec<String> {
  shown(&parse(text).expect("lyrics"))
}

#[test]
fn stamps_with_and_without_fractions_tags_and_windows_line_ends() {
  let text = "\u{feff}[ar: Somebody]\r\n[ti:Song]\r\n[00:01]One\r\n[00:02.5]Two\r\n[0:03.25] Three \r\n\
              [00:04.125]Four\r\n[01:05:50]Five\r\n";
  assert_eq!(
    lines(text),
    ["1|One", "2.5|Two", "3.25|Three", "4.125|Four", "65.5|Five"]
  );
  let l = parse(text).unwrap();
  assert_eq!(l.kind, LyricsKind::Timed);
  assert!(!l.generated);
  // A lone CR ends a line too.
  assert_eq!(lines("[00:01]a\r[00:02]b"), ["1|a", "2|b"]);
}

#[test]
fn several_stamps_repeat_the_line_and_everything_is_in_time_order() {
  assert_eq!(
    lines("[00:30.00][00:10.00] [00:20]Chorus\n[00:05]Verse"),
    ["5|Verse", "10|Chorus", "20|Chorus", "30|Chorus"]
  );
}

#[test]
fn empty_stamped_lines_are_breaks_and_other_empty_lines_are_not() {
  assert_eq!(
    lines("[00:01]One\n\n[00:02]\n[00:03]Two\n[00:09]\n"),
    ["1|One", "2|", "3|Two", "9|"]
  );
}

#[test]
fn the_offset_shifts_every_line_and_never_below_the_start() {
  assert_eq!(lines("[offset:+500]\n[00:00.20]a\n[00:02.00]b"), ["0|a", "1.5|b"]);
  assert_eq!(lines("[offset: -1000]\n[00:01]a"), ["2|a"]);
  // Wherever it stands, and not at all when it is no number.
  assert_eq!(lines("[00:01]a\n[offset:500]"), ["0.5|a"]);
  assert_eq!(lines("[offset:soon]\n[00:01]a"), ["1|a"]);
  assert_eq!(lines("[offset:-9223372036854775808]\n[00:01]a").len(), 1);
}

#[test]
fn word_stamps_go_and_the_words_stay() {
  assert_eq!(
    lines("[00:01.00] <00:01.00> Hello <00:01.40> there <00:02>\n[00:03]a <b> [c] <3\n[00:04]Hel[00:04.50]lo"),
    ["1|Hello there", "3|a <b> [c] <3", "4|Hello"]
  );
}

#[test]
fn text_without_stamps_is_plain_with_its_breaks_and_headings() {
  let l = parse("\n[Chorus: both]\nOne\n\nTwo\n[Outro]\n\n").unwrap();
  assert_eq!(l.kind, LyricsKind::Plain);
  assert_eq!(shown(&l), ["|[Chorus: both]", "|One", "|", "|Two", "|[Outro]"]);
  // Tags about the song are not words; one stray stamp does not make the lyrics timed.
  assert_eq!(lines("[ti:Song]\n[3:20]\nOne\nTwo"), ["|One", "|Two"]);
}

#[test]
fn a_line_without_a_stamp_carries_on_the_one_above() {
  assert_eq!(
    lines("credits\n[00:01]One\nmore\n[00:02]Two\n[00:03]Three"),
    ["1|One more", "2|Two", "3|Three"]
  );
}

#[test]
fn the_recognisers_mark_is_read_from_the_first_line_only() {
  assert!(parse("[re:yt-asr]\n[00:01]One").unwrap().generated);
  assert!(
    parse_bytes(b"\xef\xbb\xbf\r\n[RE:YT-ASR]\r\n[00:01]One")
      .unwrap()
      .generated
  );
  assert!(parse("[re:yt-asr]\nplain words").unwrap().generated);
  assert!(!parse("[00:01]One\n[re:yt-asr]").unwrap().generated);
  assert!(!parse("[re:another tool]\n[00:01]One").unwrap().generated);
}

#[test]
fn text_is_utf8_or_utf16_with_a_mark_or_windows_1252() {
  let text = |bytes: &[u8]| parse_bytes(bytes).unwrap().lines[0].text.clone();
  assert_eq!(text("[00:01]Café".as_bytes()), "Café");
  assert_eq!(
    text(b"[00:01]Caf\xe9 \x93hi\x94 \x80"),
    "Café \u{201c}hi\u{201d} \u{20ac}"
  );
  let utf16 = |le: bool| -> Vec<u8> {
    "\u{feff}[00:01]Ñu"
      .encode_utf16()
      .flat_map(|u| if le { u.to_le_bytes() } else { u.to_be_bytes() })
      .collect()
  };
  assert_eq!(text(&utf16(true)), "Ñu");
  assert_eq!(text(&utf16(false)), "Ñu");
  assert!(parse_bytes(b"MZ\0\0binary").is_none());
}

#[test]
fn garbage_is_no_lyrics_or_some_text_and_never_a_panic() {
  for nothing in ["", "\n\r\n ", "[ar:x]", "[00:01]", "[00:01]\n[00:02] ", "\u{feff}"] {
    assert!(parse(nothing).is_none(), "{nothing:?}");
  }
  for odd in [
    "[",
    "[00",
    "[00:",
    "[00:0",
    "[00:01",
    "[00:01.",
    "[00:01.]x",
    "[00:01.1234]x",
    "[99999:01]x",
    "[:]x",
    "[é:01]x",
    "[00:01]é<é<00:01.00",
    "<<<<[[[[>>>>]]]]",
    "[offset:]x",
    "]][[",
    "[00:01][00:0é]x",
  ] {
    let _ = parse(odd);
    for cut in 0..odd.len() {
      let _ = parse_bytes(&odd.as_bytes()[cut..]);
    }
  }
  // Every byte value, in any place.
  for a in 1..=255u8 {
    let _ = parse_bytes(&[b'[', a, b'0', b':', a, b'1', b']', a]);
  }
  assert_eq!(lines("[00:01.1234]x")[0], "|[00:01.1234]x");
}

#[test]
fn the_output_stays_bounded() {
  let many = format!("{}{}", "[00:01]".repeat(20_000), "x".repeat(50_000));
  let l = parse(&many).unwrap();
  assert_eq!(l.lines.len(), 5000);
  assert!(l.lines.iter().all(|x| x.text.len() == 500));
  let plain = "word\n".repeat(20_000);
  assert_eq!(parse(&plain).unwrap().lines.len(), 5000);
}

/// A library with one song from the fixture audio: its folder, its root and the song's path.
fn library(ext: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("lib");
  std::fs::create_dir_all(root.join("Chill")).unwrap();
  let song = root.join(format!("Chill/Tone - Fixture.{ext}"));
  let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("fixtures/audio/tone.{ext}"));
  std::fs::copy(tone, &song).unwrap();
  (dir, root, song)
}

/// Puts `text` into the song's tags with lofty directly.
fn embed(song: &Path, key: ItemKey, text: &str) {
  let mut file = lofty::read_from_path(song).unwrap();
  if file.primary_tag().is_none() {
    let kind = file.primary_tag_type();
    file.insert_tag(Tag::new(kind));
  }
  let tag = file.primary_tag_mut().unwrap();
  assert!(tag.insert_text(key, text.to_string()), "{key:?} in {song:?}");
  tag.save_to_path(song, WriteOptions::default()).unwrap();
}

fn first(root: &Path, song: &Path) -> Option<String> {
  find(root, song).unwrap().map(|l| shown(&l)[0].clone())
}

#[test]
fn the_lrc_comes_first_then_the_txt_then_the_tags() {
  let (_dir, root, song) = library("m4a");
  assert_eq!(first(&root, &song), None);
  embed(&song, ItemKey::Lyrics, "[00:07]from the tags");
  assert_eq!(first(&root, &song).as_deref(), Some("7|from the tags"));
  std::fs::write(song.with_extension("TXT"), "from the txt").unwrap();
  assert_eq!(first(&root, &song).as_deref(), Some("|from the txt"));
  let lrc = song.with_extension("Lrc");
  std::fs::write(&lrc, "[00:01]from the lrc").unwrap();
  assert_eq!(first(&root, &song).as_deref(), Some("1|from the lrc"));
  // A source with no words, too long or no text is passed over.
  std::fs::write(&lrc, "[ti:Song]\n").unwrap();
  assert_eq!(first(&root, &song).as_deref(), Some("|from the txt"));
  std::fs::write(&lrc, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
  assert_eq!(first(&root, &song).as_deref(), Some("|from the txt"));
  std::fs::write(song.with_extension("TXT"), b"\0\0\0").unwrap();
  assert_eq!(first(&root, &song).as_deref(), Some("7|from the tags"));
}

#[test]
fn another_songs_lyrics_file_is_not_this_songs() {
  let (_dir, root, song) = library("mp3");
  std::fs::write(root.join("Chill/Tone.lrc"), "[00:01]other").unwrap();
  std::fs::write(root.join("Chill/Tone - Fixture (Live).lrc"), "[00:01]other").unwrap();
  std::fs::write(root.join("Tone - Fixture.lrc"), "[00:01]other").unwrap();
  // A folder of that name is no file.
  std::fs::create_dir(song.with_extension("lrc")).unwrap();
  assert_eq!(first(&root, &song), None);
}

#[test]
fn lyrics_in_the_tags_of_every_container() {
  for ext in ["m4a", "mp3", "flac", "opus", "ogg"] {
    let (_dir, root, song) = library(ext);
    let key = if ext == "mp3" {
      ItemKey::UnsyncLyrics
    } else {
      ItemKey::Lyrics
    };
    embed(&song, key, "[re:yt-asr]\n[00:01.50]One\n[00:02.50]Two");
    let l = find(&root, &song).unwrap().expect(ext);
    assert_eq!(l.kind, LyricsKind::Timed, "{ext}");
    assert!(l.generated, "{ext}");
    assert_eq!(shown(&l), ["1.5|One", "2.5|Two"], "{ext}");
    embed(&song, key, "One\n\nTwo");
    assert_eq!(
      shown(&find(&root, &song).unwrap().expect(ext)),
      ["|One", "|", "|Two"],
      "{ext}"
    );
  }
}

#[test]
fn reading_lyrics_changes_nothing_on_disk() {
  let (_dir, root, song) = library("m4a");
  let lrc = song.with_extension("lrc");
  std::fs::write(&lrc, "[00:01]One").unwrap();
  let before = (std::fs::read(&song).unwrap(), std::fs::read(&lrc).unwrap());
  find(&root, &song).unwrap().unwrap();
  assert_eq!(before, (std::fs::read(&song).unwrap(), std::fs::read(&lrc).unwrap()));
  assert_eq!(std::fs::read_dir(root.join("Chill")).unwrap().count(), 2);
}

#[test]
fn only_songs_inside_the_library_are_read() {
  let (dir, root, song) = library("m4a");
  std::fs::write(song.with_extension("lrc"), "[00:01]One").unwrap();
  let outside = dir.path().join("Other.m4a");
  std::fs::copy(&song, &outside).unwrap();
  assert!(find(&root, &outside).is_err(), "outside the root");
  assert!(find(&root, &root.join("../Other.m4a")).is_err(), "out through ..");
  assert!(find(&root, &song.with_extension("lrc")).is_err(), "not a song");
  assert!(find(&root, &root.join("Chill/Missing.m4a")).is_err(), "not there");
  // Either separator works, as the UI sends what the scan gave it.
  let mixed = PathBuf::from(format!("{}/Chill/Tone - Fixture.m4a", root.display()));
  assert!(find(&root, &mixed).unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn a_linked_folder_does_not_lead_out_of_the_library() {
  let (dir, root, song) = library("m4a");
  let away = dir.path().join("away");
  std::fs::create_dir(&away).unwrap();
  std::fs::copy(&song, away.join("Song.m4a")).unwrap();
  std::fs::write(away.join("Song.lrc"), "[00:01]One").unwrap();
  std::os::unix::fs::symlink(&away, root.join("link")).unwrap();
  assert!(find(&root, &root.join("link/Song.m4a")).is_err());
}

#[test]
fn the_wire_shape_is_the_one_the_ui_reads() {
  let l = parse("[00:01.50]One").unwrap();
  assert_eq!(
    serde_json::to_string(&l).unwrap(),
    r#"{"kind":"timed","generated":false,"lines":[{"time":1.5,"text":"One"}]}"#
  );
  let p = parse("One").unwrap();
  assert_eq!(
    serde_json::to_string(&p).unwrap(),
    r#"{"kind":"plain","generated":false,"lines":[{"time":null,"text":"One"}]}"#
  );
}
