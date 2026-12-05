//! Clean-ups of files as downloads leave them and as no sane program would: what goes, what stays,
//! that the audio never moves, and that the plan turned round gives the file back byte for byte.

use super::*;
use crate::base64;
use crate::tags::{read, write as write_tags};
use lofty::config::WriteOptions;
use lofty::flac::FlacFile;
use lofty::id3::v2::{
  AttachedPictureFrame, BinaryFrame, CommentFrame, ExtendedTextFrame, ExtendedUrlFrame, Frame, FrameId, Id3v2Tag,
  TextInformationFrame, UrlLinkFrame,
};
use lofty::ogg::OggPictureStorage;
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::tag::TagExt;
use lofty::TextEncoding;
use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;

const ALL: &[CleanKind] = &CleanKind::ALL;

fn fixture(ext: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("fixtures/audio/tone.{ext}"))
}

fn scratch(ext: &str) -> (tempfile::TempDir, PathBuf) {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join(format!("Tone - Fixture.{ext}"));
  fs::copy(fixture(ext), &path).unwrap();
  (dir, path)
}

/// The extras as `(kind, name)`, in the order they were found.
fn found(path: &Path) -> Vec<(CleanKind, String)> {
  let a = analyse(path).unwrap();
  a.extras.into_iter().map(|e| (e.kind, e.name)).collect()
}

/// Cleans `path` the way the write path does, with every check it makes, and returns the plan. The
/// cleaned copy replaces the file.
fn clean(path: &Path, kinds: &[CleanKind]) -> Plan {
  let before = read(path).unwrap();
  let old = fs::read(path).unwrap();
  let plan = plan(path, kinds).unwrap().expect("something to remove");
  let mut new = Vec::new();
  plan.recipe.build(&mut std::io::Cursor::new(&old), &mut new).unwrap();
  let tmp = path.with_file_name(format!("copy-{}", path.file_name().unwrap().to_string_lossy()));
  fs::write(&tmp, &new).unwrap();
  assert_eq!(check(&tmp, &plan, &before).unwrap(), None);
  assert_eq!(new.len(), old.len(), "a cleaned file keeps its size");
  let mut back = Vec::new();
  plan.back.build(&mut std::io::Cursor::new(&new), &mut back).unwrap();
  assert_eq!(back, old, "turned round, the plan gives the file back exactly");
  fs::rename(&tmp, path).unwrap();
  plan
}

/// [`clean`], then nothing of these kinds is left and a second look finds nothing to do.
fn clean_all(path: &Path) -> Plan {
  let p = clean(path, ALL);
  assert_eq!(found(path), [], "nothing is left to remove");
  assert!(plan(path, ALL).unwrap().is_none(), "a second run has nothing to do");
  p
}

fn refusal(path: &Path) -> String {
  match plan(path, ALL) {
    Err(Error::Refused(m)) => m,
    Err(e) => panic!("{e:?}"),
    Ok(_) => panic!("not refused"),
  }
}

// ---- MP4 ----

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
  let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
  b.extend_from_slice(kind);
  b.extend_from_slice(body);
  b
}

fn data(code: u8, payload: &[u8]) -> Vec<u8> {
  let mut body = vec![0, 0, 0, code, 0, 0, 0, 0];
  body.extend_from_slice(payload);
  boxed(b"data", &body)
}

fn text_atom(kind: &[u8; 4], text: &str) -> Vec<u8> {
  boxed(kind, &data(1, text.as_bytes()))
}

fn free_form(mean: &str, name: &str, value: &str) -> Vec<u8> {
  let mut body = boxed(b"mean", &[&[0u8; 4], mean.as_bytes()].concat());
  body.extend(boxed(b"name", &[&[0u8; 4], name.as_bytes()].concat()));
  body.extend(data(1, value.as_bytes()));
  boxed(b"----", &body)
}

fn basics() -> Vec<Vec<u8>> {
  vec![
    text_atom(b"\xa9nam", "Café Lumière 夜"),
    text_atom(b"\xa9ART", "Señora Nube"),
    text_atom(b"\xa9alb", "Album"),
    text_atom(b"\xa9day", "20250101"),
    boxed(b"trkn", &data(0, &[0, 0, 0, 3, 0, 12, 0, 0])),
    boxed(b"disk", &data(0, &[0, 0, 0, 1, 0, 1])),
  ]
}

fn youtube_atoms() -> Vec<Vec<u8>> {
  vec![
    text_atom(b"\xa9cmt", "https://www.youtube.com/watch?v=Xk3vQ9pLm2A"),
    text_atom(b"desc", "Provided to YouTube\nby a made-up label"),
    text_atom(b"ldes", &"A long description. ".repeat(200)),
    text_atom(b"\xa9too", "Lavf60.16.100"),
    text_atom(b"\xa9gen", "Music"),
  ]
}

/// How the pieces of a hand-made m4a are laid out.
#[derive(Default)]
struct Shape {
  /// `moov` before `mdat` (faststart), as YouTube downloads are.
  faststart: bool,
  /// Boxes in `udta` before and after `meta`.
  udta_before: Vec<u8>,
  udta_after: Vec<u8>,
  /// Boxes in `meta` after `ilst`.
  meta_after: Vec<u8>,
  /// Whole boxes at the end of the file.
  tail: Vec<u8>,
  /// `ilst` with a 64-bit size field.
  wide: bool,
}

/// The template's audio with this `ilst`, its chunk offsets put right.
fn m4a(atoms: &[Vec<u8>], shape: &Shape) -> (tempfile::TempDir, PathBuf) {
  let (dir, path) = scratch("m4a");
  let old = fs::read(&path).unwrap();
  let top = super::super::mp4::children(&old, 0, old.len()).unwrap();
  let get = |k: &[u8; 4]| top.iter().find(|b| &b.kind == k).unwrap();
  let (ftyp, mdat, moov) = (get(b"ftyp"), get(b"mdat"), get(b"moov"));
  let body = atoms.concat();
  let ilst = if shape.wide {
    let mut b = vec![0, 0, 0, 1];
    b.extend_from_slice(b"ilst");
    b.extend_from_slice(&((body.len() + 16) as u64).to_be_bytes());
    b.extend(body);
    b
  } else {
    boxed(b"ilst", &body)
  };
  let mut hdlr = vec![0u8; 25];
  hdlr[8..16].copy_from_slice(b"mdirappl");
  let meta = boxed(
    b"meta",
    &[vec![0; 4], boxed(b"hdlr", &hdlr), ilst, shape.meta_after.clone()].concat(),
  );
  let udta = boxed(
    b"udta",
    &[shape.udta_before.clone(), meta, shape.udta_after.clone()].concat(),
  );
  let mut inner = Vec::new();
  for b in super::super::mp4::children(&old, moov.body, moov.end).unwrap() {
    if &b.kind != b"udta" {
      inner.extend_from_slice(&old[b.start..b.end]);
    }
  }
  inner.extend(udta);
  let mut moov = boxed(b"moov", &inner);
  let media = &old[mdat.start..mdat.end];
  let mut out = old[ftyp.start..ftyp.end].to_vec();
  let mdat_at = out.len() + if shape.faststart { moov.len() } else { 0 };
  let at = moov.windows(4).position(|w| w == b"stco").unwrap() + 12;
  let offset = u32::from_be_bytes(moov[at..at + 4].try_into().unwrap());
  let moved = offset - mdat.start as u32 + mdat_at as u32;
  moov[at..at + 4].copy_from_slice(&moved.to_be_bytes());
  if shape.faststart {
    out.extend(moov);
    out.extend_from_slice(media);
  } else {
    out.extend_from_slice(media);
    out.extend(moov);
  }
  out.extend_from_slice(&shape.tail);
  fs::write(&path, out).unwrap();
  (dir, path)
}

fn faststart() -> Shape {
  Shape {
    faststart: true,
    ..Shape::default()
  }
}

/// `count` bytes of `byte`, long enough to look like a picture to no one: the cover is any bytes.
fn picture(byte: u8, len: usize) -> Vec<u8> {
  let mut p = vec![0xff, 0xd8, 0xff, 0xe0];
  p.resize(len, byte);
  p
}

#[test]
fn a_youtube_m4a_keeps_only_the_basics() {
  for shape in [faststart(), Shape::default()] {
    let cover = boxed(b"covr", &data(13, &picture(7, 200_000)));
    let mut atoms = youtube_atoms();
    atoms.splice(1..1, basics());
    atoms.push(cover.clone());
    let (_d, path) = m4a(&atoms, &shape);
    let a = analyse(&path).unwrap();
    let kinds: Vec<CleanKind> = a.extras.iter().map(|e| e.kind).collect();
    use CleanKind::*;
    assert_eq!(kinds, [Comment, Description, Description, Encoder, VideoGenre]);
    assert_eq!(a.kept, Vec::<String>::new());
    assert_eq!(
      a.extras[1].text, "Provided to YouTube by a made-up label",
      "one line for the report"
    );
    assert!(a.extras[2].text.ends_with("...") && a.extras[2].text.len() < 130);
    let plan = clean_all(&path);
    assert_eq!(plan.extras, a.extras);
    let left: Vec<Vec<u8>> = super::super::mp4::raw_atoms(&path)
      .into_iter()
      .map(|(_, b)| b)
      .collect();
    let mut want = basics();
    want.push(cover);
    assert_eq!(left, want, "every kept atom byte-identical, in order");
    let t = read(&path).unwrap();
    assert_eq!((t.title.as_str(), t.genre.as_str()), ("Café Lumière 夜", ""));
    assert_eq!(t.comment, "");
    let bytes = fs::read(&path).unwrap();
    for gone in ["youtube.com", "made-up label", "Lavf60"] {
      assert!(!bytes.windows(gone.len()).any(|w| w == gone.as_bytes()), "{gone}");
    }
    let kept: usize = plan
      .back
      .0
      .iter()
      .map(|p| if let Piece::Data(d) = p { d.len() } else { 0 })
      .sum();
    assert!(kept < 6000, "the undo keeps what went, not the cover: {kept}");
  }
}

#[test]
fn the_audio_stays_where_it_was() {
  let mut atoms = youtube_atoms();
  atoms.extend(basics());
  let (_d, path) = m4a(&atoms, &faststart());
  let old = fs::read(&path).unwrap();
  let at = |b: &[u8]| b.windows(4).position(|w| w == b"mdat").unwrap() - 4;
  clean_all(&path);
  let new = fs::read(&path).unwrap();
  assert_eq!(at(&old), at(&new));
  assert_eq!(old[at(&old)..], new[at(&new)..]);
  assert_eq!(old[..200], new[..200]);
  // A tag edit after it still works, and takes the padding up again.
  let edit = crate::model::TagSet {
    title: Some("A much longer title than the one before".into()),
    ..Default::default()
  };
  write_tags(&path, &edit).unwrap();
  assert_eq!(read(&path).unwrap().title, "A much longer title than the one before");
  assert_eq!(found(&path), []);
}

#[test]
fn only_the_chosen_kinds_go_and_the_rest_can_follow() {
  let mut atoms = basics();
  atoms.extend(youtube_atoms());
  let (_d, path) = m4a(&atoms, &faststart());
  clean(&path, &[CleanKind::Comment]);
  let t = read(&path).unwrap();
  assert_eq!((t.comment.as_str(), t.genre.as_str()), ("", "Music"));
  assert!(plan(&path, &[CleanKind::Comment]).unwrap().is_none());
  clean(&path, &[CleanKind::VideoGenre, CleanKind::Link]);
  use CleanKind::*;
  let left: Vec<CleanKind> = found(&path).into_iter().map(|(k, _)| k).collect();
  assert_eq!(left, [Description, Description, Encoder]);
  clean_all(&path);
}

#[test]
fn what_a_player_needs_and_what_nobody_knows_stays() {
  let mut atoms = basics();
  atoms.extend([
    boxed(b"gnre", &data(0, &[0, 18])),
    text_atom(b"\xa9gen", "Music"),
    text_atom(b"\xa9lyr", "la la la"),
    boxed(b"cpil", &data(21, &[1])),
    boxed(b"pgap", &data(21, &[1])),
    boxed(b"tmpo", &data(21, &[0, 120])),
    free_form("com.apple.iTunes", "iTunSMPB", " 00000000 00000840 000001C0"),
    free_form("com.apple.iTunes", "replaygain_track_gain", "-6.48 dB"),
    free_form("com.apple.iTunes", "MusicBrainz Track Id", "1234"),
    free_form("com.apple.iTunes", "Acoustid Id", "5678"),
    free_form("com.serato.dj", "markersv2", "AAAA"),
    boxed(b"zzzz", &data(1, b"who knows")),
  ]);
  let shape = Shape {
    udta_before: boxed(b"chpl", &[1, 0, 0, 0, 0, 0, 0, 0, 0]),
    udta_after: boxed(b"Xtra", b"unknown to us"),
    meta_after: boxed(b"free", &[0; 64]),
    tail: boxed(b"free", &[0; 12]),
    ..faststart()
  };
  let (_d, path) = m4a(&atoms, &shape);
  let before = fs::read(&path).unwrap();
  let a = analyse(&path).unwrap();
  assert_eq!(
    a.extras,
    Vec::new(),
    "a numeric genre beside it makes \"Music\" doubtful"
  );
  assert_eq!(a.kept, ["zzzz"]);
  assert!(plan(&path, ALL).unwrap().is_none());
  assert_eq!(fs::read(&path).unwrap(), before);

  // With one thing to remove, all of it is still there afterwards, byte for byte.
  atoms.push(free_form("com.apple.iTunes", "iTunes_CDDB_1", "B70A3C0D"));
  let (_d, path) = m4a(&atoms, &shape);
  clean_all(&path);
  let left: Vec<Vec<u8>> = super::super::mp4::raw_atoms(&path)
    .into_iter()
    .map(|(_, b)| b)
    .collect();
  assert_eq!(left, atoms[..atoms.len() - 1]);
  let bytes = fs::read(&path).unwrap();
  for kept in [&b"chpl"[..], b"Xtra", b"unknown to us"] {
    assert!(bytes.windows(kept.len()).any(|w| w == kept));
  }
}

#[test]
fn duplicate_atoms_several_values_and_odd_boxes() {
  // Two comments, a genre of two values, padding inside the ilst, a 64-bit ilst size.
  let mut two = data(1, b"Music");
  two.extend(data(1, b"Dream Pop"));
  let mut atoms = basics();
  atoms.extend([
    text_atom(b"\xa9cmt", "one"),
    boxed(b"free", &[0; 8]),
    text_atom(b"\xa9cmt", "two"),
    boxed(b"\xa9gen", &two),
    text_atom(b"\xa9cmt", "one"),
  ]);
  let shape = Shape {
    wide: true,
    ..Shape::default()
  };
  let (_d, path) = m4a(&atoms, &shape);
  assert_eq!(
    found(&path),
    vec![(CleanKind::Comment, "©cmt".to_string()); 3],
    "a real genre beside the category keeps both"
  );
  clean_all(&path);
  let left = super::super::mp4::raw_atoms(&path);
  assert_eq!(left.len(), basics().len() + 1);

  // An ilst of nothing but extras becomes an empty one.
  let (_d, path) = m4a(&youtube_atoms(), &faststart());
  clean_all(&path);
  assert!(super::super::mp4::raw_atoms(&path).is_empty());
}

#[test]
fn only_the_first_picture_of_an_m4a_is_its_cover() {
  let front = data(13, &picture(1, 5000));
  let mut covers = front.clone();
  covers.extend(data(13, &picture(2, 300_000)));
  covers.extend(data(14, &picture(3, 700)));
  let mut atoms = basics();
  atoms.insert(0, boxed(b"covr", &covers));
  atoms.push(boxed(b"covr", &data(13, &picture(4, 900))));
  let (_d, path) = m4a(&atoms, &faststart());
  let sizes: Vec<u64> = analyse(&path).unwrap().extras.iter().map(|e| e.bytes).collect();
  assert_eq!(sizes, [300_016, 716, 924]);
  let art = read(&path).unwrap().art_hash;
  clean_all(&path);
  assert_eq!(read(&path).unwrap().art_hash, art);
  let left = super::super::mp4::raw_atoms(&path);
  assert_eq!(left[0].1, boxed(b"covr", &front));
  assert_eq!(left.len(), atoms.len() - 1);

  // A picture box that cannot be read: every picture is kept.
  let mut odd = front;
  odd.extend(data(13, &[]));
  let (_d, path) = m4a(&[boxed(b"covr", &odd)], &faststart());
  assert_eq!(found(&path), []);
}

#[test]
fn an_m4a_without_a_tag_or_with_a_broken_one() {
  let (_d, path) = scratch("m4a");
  assert_eq!(found(&path), [(CleanKind::Encoder, "©too".to_string())]);
  let mut atoms = basics();
  atoms.extend(youtube_atoms());
  let (_d, path) = m4a(&atoms, &faststart());
  let whole = fs::read(&path).unwrap();
  // Cut off anywhere, or with a size that lies: an error, never a panic, never a plan.
  for cut in [3, 40, 100, whole.len() / 2, whole.len() - 1] {
    fs::write(&path, &whole[..cut]).unwrap();
    assert!(plan(&path, ALL).is_err(), "cut at {cut}");
  }
  for kind in [b"moov", b"udta", b"meta", b"ilst", b"desc"] {
    let mut bad = whole.clone();
    let at = bad.windows(4).position(|w| w == kind).unwrap();
    bad[at - 4..at].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
    fs::write(&path, bad).unwrap();
    assert!(plan(&path, ALL).is_err(), "{kind:?}");
  }
  // A second moov: which tag is the file's cannot be said.
  let mut two = whole.clone();
  two.extend(boxed(b"moov", &[]));
  fs::write(&path, two).unwrap();
  let m = refusal(&path);
  assert_eq!(m.lines().next().unwrap(), "its other tags could not be kept exactly");
}

// ---- ID3v2 ----

fn text(id: &'static str, enc: TextEncoding, value: &str) -> Frame<'static> {
  Frame::Text(TextInformationFrame::new(
    FrameId::Valid(Cow::Borrowed(id)),
    enc,
    value.to_string(),
  ))
}

fn apic(ty: PictureType, data: Vec<u8>) -> Frame<'static> {
  Frame::Picture(AttachedPictureFrame::new(
    TextEncoding::Latin1,
    Picture::unchecked(data).pic_type(ty).mime_type(MimeType::Jpeg).build(),
  ))
}

fn mp3(v23: bool, frames: Vec<Frame<'static>>) -> (tempfile::TempDir, PathBuf) {
  let (dir, path) = scratch("mp3");
  let mut tag = Id3v2Tag::new();
  for f in frames {
    // `insert` replaces a frame of the same id where the format allows only one.
    let _ = tag.insert(f);
  }
  tag
    .save_to_path(&path, WriteOptions::new().use_id3v23(v23).remove_others(false))
    .unwrap();
  (dir, path)
}

fn download_frames() -> Vec<Frame<'static>> {
  let utf = TextEncoding::UTF16;
  vec![
    text("TIT2", utf, "Café Lumière"),
    text("TPE1", utf, "Señora Nube"),
    text("TALB", utf, "Album"),
    text("TRCK", TextEncoding::Latin1, "3/12"),
    Frame::Comment(CommentFrame::new(
      utf,
      *b"XXX",
      "",
      "https://www.youtube.com/watch?v=Xk3vQ9pLm2A".to_string(),
    )),
    Frame::Comment(CommentFrame::new(
      TextEncoding::Latin1,
      *b"eng",
      "iTunNORM",
      " 0000044E 0000044E".to_string(),
    )),
    Frame::UserText(ExtendedTextFrame::new(
      utf,
      "description",
      "Müsic by nobody".to_string(),
    )),
    Frame::UserText(ExtendedTextFrame::new(utf, "purl", "https://example.com".to_string())),
    Frame::UserText(ExtendedTextFrame::new(
      TextEncoding::Latin1,
      "replaygain_track_gain",
      "-6.48 dB".to_string(),
    )),
    Frame::UserText(ExtendedTextFrame::new(
      TextEncoding::Latin1,
      "MusicBrainz Album Id",
      "1234".to_string(),
    )),
    Frame::UserText(ExtendedTextFrame::new(
      TextEncoding::Latin1,
      "nobody knows",
      "what".to_string(),
    )),
    Frame::UserUrl(ExtendedUrlFrame::new(utf, "x", Cow::Borrowed("https://example.com/b"))),
    Frame::Url(UrlLinkFrame::new(
      FrameId::Valid(Cow::Borrowed("WOAF")),
      "https://example.com/c",
    )),
    text("TSSE", TextEncoding::Latin1, "Lavf60.16.100"),
    text("TCOP", utf, "© 2025 Nobody"),
    text("TCON", utf, "People & Blogs"),
    apic(PictureType::Artist, picture(5, 400)),
    apic(PictureType::CoverFront, picture(6, 5000)),
    apic(PictureType::CoverBack, picture(7, 600)),
    Frame::Binary(BinaryFrame::new(
      FrameId::Valid(Cow::Borrowed("XYZW")),
      vec![1, 2, 3, 0xff, 0x00],
    )),
  ]
}

#[test]
fn a_downloaded_mp3_keeps_only_the_basics() {
  for v23 in [true, false] {
    let (_d, path) = mp3(v23, download_frames());
    let a = analyse(&path).unwrap();
    let mut names: Vec<&str> = a.extras.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
      names,
      [
        "APIC",
        "APIC",
        "COMM",
        "TCON",
        "TCOP",
        "TSSE",
        "TXXX:description",
        "TXXX:nobody knows",
        "TXXX:purl",
        "WOAF",
        "WXXX:x"
      ],
      "v2.3: {v23}"
    );
    let says = |n: &str| a.extras.iter().find(|e| e.name == n).unwrap().text.clone();
    assert_eq!(says("COMM"), "https://www.youtube.com/watch?v=Xk3vQ9pLm2A");
    assert_eq!(says("TXXX:description"), "Müsic by nobody");
    assert_eq!(says("WOAF"), "https://example.com/c");
    assert_eq!(says("WXXX:x"), "https://example.com/b");
    assert_eq!(a.kept, ["XYZW"], "kept, and said so");
    let before = read(&path).unwrap();
    clean_all(&path);
    let after = read(&path).unwrap();
    assert_eq!((after.comment.as_str(), after.genre.as_str()), ("", ""));
    assert_eq!(
      after.art_hash, before.art_hash,
      "the front cover, not the first picture"
    );
    assert_eq!(after.title, "Café Lumière");
    let (_, left) = super::super::id3::raw_frames(&path, super::super::id3::Host::Leading);
    let mut ids: Vec<&str> = left.iter().map(|(id, _)| id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(
      ids,
      ["APIC", "COMM", "TALB", "TIT2", "TPE1", "TRCK", "TXXX", "TXXX", "XYZW"]
    );
    // The tag keeps its length, so the audio is where it was; a later tag edit still works.
    let edit = crate::model::TagSet {
      title: Some("New".into()),
      ..Default::default()
    };
    write_tags(&path, &edit).unwrap();
    assert_eq!(read(&path).unwrap().title, "New");
  }
}

#[test]
fn id3v1_and_ape_tags_are_kept_and_named() {
  let (_d, path) = mp3(true, download_frames());
  let mut bytes = fs::read(&path).unwrap();
  let mut ape = b"APETAGEX".to_vec();
  ape.extend_from_slice(&2000u32.to_le_bytes());
  ape.extend_from_slice(&32u32.to_le_bytes());
  ape.extend_from_slice(&[0; 16]);
  let mut v1 = b"TAG".to_vec();
  v1.resize(128, b' ');
  bytes.extend(&ape);
  bytes.extend(&v1);
  fs::write(&path, &bytes).unwrap();
  assert_eq!(analyse(&path).unwrap().kept, ["ID3v1 tag", "APE tag", "XYZW"]);
  clean_all(&path);
  assert!(fs::read(&path).unwrap().ends_with(&[ape, v1].concat()));
}

#[test]
fn tags_that_are_not_plain_are_refused() {
  let (_d, path) = mp3(false, download_frames());
  let whole = fs::read(&path).unwrap();
  let flagged = |at: usize, value: u8| {
    let mut b = whole.clone();
    b[at] = value;
    fs::write(&path, b).unwrap();
    refusal(&path)
  };
  for (at, value) in [(3, 2), (5, 0x80), (5, 0x40), (5, 0x10)] {
    let m = flagged(at, value);
    assert!(
      m.starts_with("its other tags could not be kept exactly"),
      "{at} {value:#x}: {m}"
    );
  }
  // Data where the padding should be.
  let (_d, path) = mp3(false, download_frames());
  let mut b = fs::read(&path).unwrap();
  let size = 10 + super::super::bytes::syncsafe(&b[6..10]) as usize;
  assert_eq!(b[size - 1], 0, "the writer leaves padding");
  b[size - 1] = 7;
  fs::write(&path, b).unwrap();
  assert!(refusal(&path).contains("padding"));
  // A tag of nothing but extras would be left empty.
  let (_d, path) = mp3(false, vec![text("TSSE", TextEncoding::Latin1, "Lavf")]);
  assert_eq!(refusal(&path), "its tag holds nothing else");
  // An MP3 without any ID3v2 tag has nothing to remove.
  let audio = fs::read(fixture("mp3")).unwrap();
  let skip = 10 + super::super::bytes::syncsafe(&audio[6..10]) as usize;
  fs::write(&path, &audio[skip..]).unwrap();
  assert_eq!(found(&path), []);
}

/// A `moov` box with a 64-bit size: the item check does not find the tag in it, so nothing is promised.
#[test]
fn a_tag_the_check_does_not_find_is_refused() {
  let mut atoms = basics();
  atoms.extend(youtube_atoms());
  let (_d, path) = m4a(&atoms, &Shape::default());
  let old = fs::read(&path).unwrap();
  let mut out = Vec::new();
  for b in super::super::mp4::children(&old, 0, old.len()).unwrap() {
    if &b.kind == b"moov" {
      out.extend([0, 0, 0, 1]);
      out.extend(b"moov");
      out.extend(((b.end - b.start + 8) as u64).to_be_bytes());
      out.extend(&old[b.body..b.end]);
    } else {
      out.extend(&old[b.start..b.end]);
    }
  }
  fs::write(&path, out).unwrap();
  let m = refusal(&path);
  assert!(m.starts_with("its other tags could not be kept exactly"), "{m}");
}

// ---- FLAC ----

fn flac(comments: &[(&str, &str)], pictures: &[(PictureType, Vec<u8>)]) -> (tempfile::TempDir, PathBuf) {
  let (dir, path) = scratch("flac");
  use lofty::file::AudioFile;
  let mut file = FlacFile::read_from(&mut fs::File::open(&path).unwrap(), lofty::config::ParseOptions::new()).unwrap();
  let mut vc = file.remove_vorbis_comments().unwrap_or_default();
  let _ = vc.take_items();
  for (k, v) in comments {
    vc.push(k.to_string(), v.to_string());
  }
  file.set_vorbis_comments(vc);
  for (ty, data) in pictures {
    let p = Picture::unchecked(data.clone())
      .pic_type(*ty)
      .mime_type(MimeType::Jpeg)
      .build();
    file.insert_picture(p, Some(PictureInformation::default())).unwrap();
  }
  file.save_to_path(&path, WriteOptions::default()).unwrap();
  (dir, path)
}

const DOWNLOAD_COMMENTS: [(&str, &str); 11] = [
  ("TITLE", "Café Lumière"),
  ("PURL", "https://example.com"),
  ("ARTIST", "Señora Nube"),
  ("COMMENT", "https://example.com/watch"),
  ("REPLAYGAIN_TRACK_GAIN", "-6.48 dB"),
  ("DESCRIPTION", "Words"),
  ("SYNOPSIS", "More words"),
  ("GENRE", "Entertainment"),
  ("ENCODER", "Lavf60"),
  ("DATE", "2025"),
  ("MUSICBRAINZ_TRACKID", "1234"),
];

const LEFT: [&[u8]; 5] = [
  b"TITLE=Caf\xc3\xa9 Lumi\xc3\xa8re",
  b"ARTIST=Se\xc3\xb1ora Nube",
  b"REPLAYGAIN_TRACK_GAIN=-6.48 dB",
  b"DATE=2025",
  b"MUSICBRAINZ_TRACKID=1234",
];

#[test]
fn a_flac_keeps_the_basics_and_its_front_cover() {
  let pictures = [
    (PictureType::Artist, picture(1, 900)),
    (PictureType::CoverFront, picture(2, 4000)),
    (PictureType::CoverBack, picture(3, 70_000)),
  ];
  let (_d, path) = flac(&DOWNLOAD_COMMENTS, &pictures);
  let kinds: Vec<CleanKind> = found(&path).into_iter().map(|(k, _)| k).collect();
  assert_eq!(kinds.len(), 6 + 2);
  let art = read(&path).unwrap().art_hash;
  clean_all(&path);
  let t = read(&path).unwrap();
  assert_eq!(t.art_hash, art);
  assert_eq!((t.genre.as_str(), t.comment.as_str()), ("", ""));
  let (left, pics) = super::super::vorbis::raw_comments(&path, None);
  assert_eq!(left, LEFT.map(<[u8]>::to_vec));
  assert_eq!(pics.len(), 1);
  let edit = crate::model::TagSet {
    title: Some("New".into()),
    ..Default::default()
  };
  write_tags(&path, &edit).unwrap();
  assert_eq!(read(&path).unwrap().title, "New");
}

/// What the sheet says is always kept: the field that says which speaker each channel is for (without it
/// a 2.1 file plays as 3.0), loudness, dates, sort names, credits, numbers, lyrics, ratings.
#[test]
fn a_flac_keeps_its_channel_map_and_the_fields_the_sheet_names() {
  let kept = [
    ("TITLE", "Wide"),
    ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK", "0x000B"),
    ("MP3GAIN_MINMAX", "089,178"),
    ("ORIGYEAR", "1974"),
    ("RECORDINGDATE", "1974-02-03"),
    ("ARTISTSORTORDER", "Nube, Se\u{f1}ora"),
    ("ALBUMARTISTSSORT", "Nube"),
    ("INVOLVEDPEOPLE", "producer:Someone"),
    ("TRACKNUM", "3"),
    ("SYNCEDLYRIC", "[00:01.00]La"),
    ("LYRIC", "La"),
    ("RATING WMP", "255"),
    ("CUEPOINTS", "1"),
    ("ENERGY", "7"),
  ];
  let mut all = kept.to_vec();
  all.push(("COMMENT", "https://example.com/watch"));
  let (_d, path) = flac(&all, &[]);
  assert_eq!(found(&path), [(CleanKind::Comment, "COMMENT".to_string())]);
  clean_all(&path);
  let (left, _) = super::super::vorbis::raw_comments(&path, None);
  let want: Vec<Vec<u8>> = kept.iter().map(|(k, v)| format!("{k}={v}").into_bytes()).collect();
  assert_eq!(left, want);
}

/// The last metadata block carries a flag: whichever block that is, the stream still ends its metadata
/// there.
#[test]
fn a_flac_whose_last_block_is_cleaned_still_ends_its_metadata() {
  let (_d, path) = flac(&DOWNLOAD_COMMENTS, &[(PictureType::CoverFront, picture(2, 4000))]);
  // Rebuild the file without its PADDING, the comments last.
  let old = fs::read(&path).unwrap();
  let (mut blocks, mut pos) = (Vec::new(), 4);
  loop {
    let len = u32::from_be_bytes([0, old[pos + 1], old[pos + 2], old[pos + 3]]) as usize;
    let (first, block) = (old[pos], old[pos..pos + 4 + len].to_vec());
    pos += 4 + len;
    if first & 0x7f != 1 {
      blocks.push(block);
    }
    if first & 0x80 != 0 {
      break;
    }
  }
  for comments_last in [true, false] {
    blocks.sort_by_key(|b| (b[0] & 0x7f != 0, (b[0] & 0x7f == 4) == comments_last));
    let mut out = b"fLaC".to_vec();
    let n = blocks.len();
    for (i, b) in blocks.iter().enumerate() {
      out.push((b[0] & 0x7f) | if i + 1 == n { 0x80 } else { 0 });
      out.extend_from_slice(&b[1..]);
    }
    out.extend_from_slice(&old[pos..]);
    fs::write(&path, out).unwrap();
    clean_all(&path);
    assert_eq!(read(&path).unwrap().title, "Café Lumière");
  }
}

// ---- Ogg ----

fn ogg(ext: &str, comments: &[(&str, &str)], pictures: &[(PictureType, usize)]) -> (tempfile::TempDir, PathBuf) {
  let (dir, path) = scratch(ext);
  use lofty::file::AudioFile;
  let mut reader = fs::File::open(&path).unwrap();
  let options = lofty::config::ParseOptions::new();
  let mut vc = if ext == "opus" {
    lofty::ogg::OpusFile::read_from(&mut reader, options)
      .unwrap()
      .remove_vorbis_comments()
  } else {
    lofty::ogg::VorbisFile::read_from(&mut reader, options)
      .unwrap()
      .remove_vorbis_comments()
  };
  drop(reader);
  let _ = vc.take_items();
  for (k, v) in comments {
    vc.push(k.to_string(), v.to_string());
  }
  for (ty, len) in pictures {
    let p = Picture::unchecked(picture(9, *len))
      .pic_type(*ty)
      .mime_type(MimeType::Jpeg)
      .build();
    vc.insert_picture(p, Some(PictureInformation::default())).unwrap();
  }
  vc.save_to_path(&path, WriteOptions::default()).unwrap();
  (dir, path)
}

#[test]
fn ogg_vorbis_and_opus_keep_the_basics_whatever_the_pages() {
  // Without pictures, with covers that spread the comments over several pages.
  let sets: [&[(PictureType, usize)]; 3] = [
    &[],
    &[(PictureType::CoverFront, 150_000)],
    &[
      (PictureType::CoverBack, 40_000),
      (PictureType::CoverFront, 100_000),
      (PictureType::Artist, 3),
    ],
  ];
  for ext in ["ogg", "opus"] {
    for pictures in sets {
      let (_d, path) = ogg(ext, &DOWNLOAD_COMMENTS, pictures);
      let before = read(&path).unwrap();
      let n = found(&path).len();
      assert_eq!(n, 6 + pictures.len().saturating_sub(1), "{ext} {}", pictures.len());
      let plan = clean_all(&path);
      let t = read(&path).unwrap();
      assert_eq!(t.art_hash, before.art_hash);
      assert_eq!((t.title.as_str(), t.genre.as_str()), ("Café Lumière", ""));
      let codec = if ext == "opus" {
        super::super::vorbis::Codec::Opus
      } else {
        super::super::vorbis::Codec::Vorbis
      };
      let (left, _) = super::super::vorbis::raw_comments(&path, Some(codec));
      assert_eq!(left[..5], LEFT.map(<[u8]>::to_vec));
      if pictures.len() == 1 {
        let kept: usize = plan
          .back
          .0
          .iter()
          .map(|p| if let Piece::Data(d) = p { d.len() } else { 0 })
          .sum();
        assert!(kept < 2000, "the cover that moved up is not in the record: {kept}");
      }
      // The cleaned stream is one lofty edits and reads again.
      let edit = crate::model::TagSet {
        title: Some("New".into()),
        ..Default::default()
      };
      write_tags(&path, &edit).unwrap();
      assert_eq!(read(&path).unwrap().title, "New");
    }
  }
}

#[test]
fn ogg_comments_nobody_can_place_are_kept() {
  let (_d, path) = ogg(
    "opus",
    &[("TITLE", "A"), ("GENRE", "Music"), ("GENRE", "Dream Pop")],
    &[],
  );
  assert_eq!(found(&path), [], "a real genre beside the category keeps both");
  let odd = base64::encode(&[0, 0]);
  let (_d, path) = ogg(
    "opus",
    &[("TITLE", "A"), ("METADATA_BLOCK_PICTURE", &odd)],
    &[(PictureType::CoverFront, 100), (PictureType::CoverBack, 100)],
  );
  // lofty may keep or drop the odd one; with a picture that cannot be read none is an extra.
  let raw = super::super::vorbis::raw_comments(&path, Some(super::super::vorbis::Codec::Opus)).0;
  if raw.iter().any(|c| c.ends_with(odd.as_bytes())) {
    assert_eq!(found(&path), []);
  }
}

/// A video's keywords as a download wrote them: 473 characters, with a few real genres among them.
fn keywords() -> String {
  let mut list = "deep house mix, deep house, dj set, Some Band, Some Album, techno, Some Band live".to_string();
  for i in 0.. {
    list += &format!(", keyword {i} of a video");
    if list.len() > 449 {
      break;
    }
  }
  list += &"x".repeat(473usize.saturating_sub(list.len()));
  list
}

#[test]
fn a_genre_that_is_a_list_of_keywords_goes_in_every_format() {
  let list = keywords();
  assert_eq!(list.len(), 473);
  let mut atoms = basics();
  atoms.push(text_atom(b"\xa9gen", &list));
  let fields = [("TITLE", "A"), ("ARTIST", "B"), ("GENRE", &list[..])];
  for (_d, path) in [
    m4a(&atoms, &faststart()),
    mp3(
      false,
      vec![
        text("TIT2", TextEncoding::UTF8, "A"),
        text("TCON", TextEncoding::UTF8, &list),
      ],
    ),
    mp3(
      true,
      vec![
        text("TIT2", TextEncoding::UTF16, "A"),
        text("TCON", TextEncoding::UTF16, &list),
      ],
    ),
    flac(&fields, &[]),
    ogg("opus", &fields, &[]),
    ogg("ogg", &fields, &[]),
  ] {
    let a = analyse(&path).unwrap();
    let mine: Vec<_> = a.extras.iter().filter(|e| e.kind == CleanKind::KeywordGenre).collect();
    assert_eq!(mine.len(), 1, "{path:?}: {a:?}");
    assert_eq!(mine[0].text, list, "shown whole: {path:?}");
    assert!(
      plan(&path, &[CleanKind::VideoGenre]).unwrap().is_none(),
      "it is no video category: {path:?}"
    );
    let before = read(&path).unwrap();
    clean(&path, &[CleanKind::KeywordGenre]);
    let after = read(&path).unwrap();
    assert_eq!((after.genre.as_str(), after.genres.len()), ("", 0), "{path:?}");
    assert_eq!(after.title, before.title);
  }
}

#[test]
fn a_genre_that_may_be_one_is_never_taken_for_keywords() {
  let flac_genres = |genres: &[&str]| {
    let mut fields = vec![("TITLE", "A")];
    fields.extend(genres.iter().map(|g| ("GENRE", *g)));
    let (_d, path) = flac(&fields, &[]);
    found(&path)
      .into_iter()
      .filter(|(k, _)| matches!(k, CleanKind::KeywordGenre | CleanKind::VideoGenre))
      .count()
  };
  for kept in [
    &["Rock"][..],
    &["Dungeon Swing"],
    &["Dungeon Swing", "Moon Polka"],
    &["Deep House, Tech House, Leftfield, Broken Beat"],
    &["Rock", "Blues", "Dungeon Swing"],
    // More known ones, in fields of their own.
    &["Rock", "Jazz", "Pop", "Soul", "Some Band, Some Album, dj set"],
  ] {
    assert_eq!(flac_genres(kept), 0, "{kept:?}");
  }
  // A video category beside the keywords goes with them, and fields of their own count together.
  assert_eq!(flac_genres(&["Music", "Some Band, Some Album, dj set"]), 2);
  assert_eq!(flac_genres(&["Some Band", "Some Album", "dj set"]), 3);
  // A number beside the list is a genre someone chose, and a value that is empty or no text may be one.
  for beside in [
    boxed(b"gnre", &data(0, &[0, 18])),
    text_atom(b"\xa9gen", ""),
    boxed(b"\xa9gen", &data(0, &[1, 2, 3])),
  ] {
    let mut atoms = basics();
    atoms.extend([beside, text_atom(b"\xa9gen", &keywords())]);
    let (_d, path) = m4a(&atoms, &faststart());
    assert_eq!(found(&path), []);
  }
}

#[test]
fn opus_data_after_the_comments_leaves_no_room() {
  let (_d, path) = scratch("opus");
  assert_eq!(found(&path), [(CleanKind::Encoder, "encoder".to_string())]);
  // One byte with its first bit set at the end of the comment packet: "keep this".
  let old = fs::read(&path).unwrap();
  let second = old[1..].windows(4).position(|w| w == b"OggS").unwrap() + 1;
  let segments = usize::from(old[second + 26]);
  let lacing = &old[second + 27..second + 27 + segments];
  let len: usize = lacing.iter().map(|&l| usize::from(l)).sum();
  let end = second + 27 + segments + len;
  let mut page = old[second..end].to_vec();
  let last = page[26 + segments];
  assert!(last < 255);
  page[26 + segments] = last + 1;
  page.push(1);
  page[22..26].fill(0);
  let mut out = old[..second].to_vec();
  out.extend(page);
  out.extend_from_slice(&old[end..]);
  fs::write(&path, out).unwrap();
  assert!(refusal(&path).contains("leaves no room"));
}

// ---- all formats ----

#[test]
fn other_formats_are_left_alone() {
  let dir = tempfile::tempdir().unwrap();
  let wav = dir.path().join("a.wav");
  let mut b = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\0\0".to_vec();
  b.resize(44, 0);
  fs::write(&wav, b).unwrap();
  assert_eq!(
    analyse(&wav).unwrap_err().reason(),
    "the app cannot clean wav files yet"
  );
  let noise = dir.path().join("b.mp3");
  fs::write(&noise, b"not audio at all").unwrap();
  let _ = analyse(&noise); // whatever it is: no panic
  fs::write(&noise, b"").unwrap();
  let _ = analyse(&noise);
}

/// A copy that differs anywhere it should not is not let through, whichever check sees it first.
#[test]
fn a_cleaned_copy_that_differs_anywhere_else_is_caught() {
  let mut atoms = basics();
  atoms.extend(youtube_atoms());
  let (_d, path) = m4a(&atoms, &faststart());
  let before = read(&path).unwrap();
  let old = fs::read(&path).unwrap();
  let plan = plan(&path, ALL).unwrap().unwrap();
  let mut new = Vec::new();
  plan.recipe.build(&mut std::io::Cursor::new(&old), &mut new).unwrap();
  let tmp = path.with_file_name("copy.m4a");
  let caught = |name: &str, f: &dyn Fn(&mut Vec<u8>)| {
    let mut bad = new.clone();
    f(&mut bad);
    fs::write(&tmp, &bad).unwrap();
    assert!(!matches!(check(&tmp, &plan, &before), Ok(None)), "{name}");
  };
  caught("one audio byte", &|b| {
    let at = b.len() - 100;
    b[at] ^= 1;
  });
  caught("the title", &|b| {
    let at = b.windows(4).position(|w| w == b"\xa9nam").unwrap();
    b[at + 22] ^= 1;
  });
  caught("cut short", &|b| b.truncate(b.len() - 1));
  caught("an extra left in", &|b| *b = old.clone());
  caught("a kept atom gone", &|b| {
    let at = b.windows(4).position(|w| w == b"\xa9alb").unwrap();
    b[at..at + 4].copy_from_slice(b"free");
  });
}
