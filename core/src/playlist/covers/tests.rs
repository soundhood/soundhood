use super::*;
use crate::model::DeviceId;

/// A grey JPEG of this size.
fn jpeg(w: u32, h: u32) -> Vec<u8> {
  let mut out = std::io::Cursor::new(Vec::new());
  image::RgbImage::from_pixel(w, h, image::Rgb([90, 90, 90]))
    .write_to(&mut out, image::ImageFormat::Jpeg)
    .unwrap();
  out.into_inner()
}

/// Where the frame header starts.
fn frame_at(j: &[u8]) -> usize {
  j.windows(2).position(|w| w == [0xff, 0xc0]).expect("a baseline frame")
}

fn cover(name: &str, time: u64, id: &str, mix: bool) -> CoverFile {
  CoverFile {
    key: key(name),
    time,
    id: id.into(),
    mix,
  }
}

#[test]
fn a_key_is_the_name_whatever_its_case_or_unicode_form() {
  let k = key("Caf\u{e9} Mix");
  assert_eq!(k.len(), 16);
  assert_eq!(k, key("CAF\u{c9} mix"));
  assert_eq!(k, key("Cafe\u{301} Mix"));
  assert_ne!(k, key("Cafe Mix"));
  // Written down for good: another rule would lose every cover that is there.
  assert_eq!(key("Gym"), &blake3::hash(b"gym").to_hex().as_str()[..16]);
  assert_eq!(key("Gym"), "a6b105e38ec97167");
}

#[test]
fn only_names_of_the_exact_shape_are_covers() {
  let f = cover("Gym", 1_790_000_000_000, "0a1b2c3d", false);
  let name = format!("{}.001790000000000-0a1b2c3d.jpg", f.key);
  assert_eq!(f.name(), name);
  assert_eq!(CoverFile::parse(&name), Some(f.clone()));
  let mix = cover("Gym", LAST_TIME, "0a1b2c3d", true);
  assert_eq!(CoverFile::parse(&mix.name()), Some(mix.clone()));
  assert_eq!(f.rel().unwrap().as_str(), format!("_Playlists/_covers/{name}"));
  for bad in [
    name.to_uppercase(),
    name.replace(".jpg", ".jpeg"),
    name.replace(".jpg", ".jpg.partial"),
    name.replace(".jpg", " (1).jpg"),
    name.replace(".jpg", ""),
    name.replace(".0017", ".17"),
    name.replace("0a1b2c3d", "0a1b2c3"),
    name.replace("0a1b2c3d", "0a1b2c3g"),
    format!("../{name}"),
    format!("x/{name}"),
    format!(".soundhood-tmp-{name}"),
    ".nomedia".into(),
    String::new(),
  ] {
    assert_eq!(CoverFile::parse(&bad), None, "{bad}");
  }
}

#[test]
fn the_newest_by_time_then_id_is_the_cover() {
  let d = tempfile::tempdir().unwrap();
  assert_eq!(current(d.path(), "Gym").unwrap(), None);
  let dir = dir(d.path());
  std::fs::create_dir_all(&dir).unwrap();
  let put = |f: CoverFile| {
    std::fs::write(dir.join(f.name()), b"x").unwrap();
    f
  };
  put(cover("Gym", 5, "ffffffff", false));
  let newest = put(cover("Gym", 10, "0000000b", false));
  put(cover("Gym", 10, "0000000a", true));
  put(cover("Gym", 9, "ffffffff", true));
  let other = put(cover("Chill", 3, "00000000", true));
  std::fs::write(dir.join("holiday.jpg"), b"theirs").unwrap();
  assert_eq!(current(d.path(), "gYM").unwrap(), Some(newest.clone()));
  assert_eq!(current(d.path(), "Chill").unwrap(), Some(other));
  let list = |name: &str| PlaylistFile {
    name: name.into(),
    entries: vec![],
    cover: None,
  };
  let mut lists = [list("Gym"), list("Chill"), list("Focus")];
  fill(d.path(), &mut lists);
  assert_eq!(lists[0].cover, Some(newest.name()));
  assert_eq!((&lists[1].cover, &lists[2].cover), (&None, &None), "the mix");
}

/// What a list is on the wire: no word about a cover for the mix.
#[test]
fn a_list_without_a_picture_says_nothing_of_one() {
  let mut p = PlaylistFile {
    name: "Gym".into(),
    entries: vec![],
    cover: None,
  };
  assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"name":"Gym","entries":[]}"#);
  p.cover = Some("x".into());
  let json = serde_json::to_string(&p).unwrap();
  assert_eq!(json, r#"{"name":"Gym","entries":[],"cover":"x"}"#);
  assert_eq!(serde_json::from_str::<PlaylistFile>(&json).unwrap(), p);
}

#[test]
fn a_jpeg_is_taken_by_its_own_header() {
  assert_eq!(jpeg_size(&jpeg(640, 480)), Some((640, 480)));
  let j = jpeg(100, 70);
  // Notes and fill bytes before the frame.
  let note = [
    0xff, 0xff, 0xff, 0xe1, 0x00, 0x06, b'E', b'x', b'i', b'f', 0xff, 0xfe, 0x00, 0x02,
  ];
  let noted = [&j[..2], &note, &j[2..]].concat();
  assert_eq!(jpeg_size(&noted), Some((100, 70)));
  assert!(check(&noted).is_ok());

  let at = frame_at(&j);
  let with = |i: usize, v: u8| {
    let mut b = j.clone();
    b[at + i] = v;
    b
  };
  assert_eq!(jpeg_size(&with(1, 0xc2)), Some((100, 70)), "a progressive frame");
  for (what, bytes) in [
    ("nothing", Vec::new()),
    ("a PNG", b"\x89PNG\r\n\x1a\n and more and more".to_vec()),
    ("text", b"not a picture at all".to_vec()),
    ("only the start", j[..4].to_vec()),
    ("cut off in the frame header", j[..at + 8].to_vec()),
    ("no frame", [&j[..at], &[0xff, 0xda, 0x00, 0x02]].concat()),
    ("a part longer than the file", with(2, 0xff)),
    ("a lossless frame", with(1, 0xc3)),
    ("12 bits", with(4, 12)),
    ("two colours", with(9, 2)),
    (
      "a part of no length",
      [&j[..2], &[0xff, 0xe0, 0x00, 0x00], &j[2..]].concat(),
    ),
    ("only fill bytes", [&j[..2], &[0xff; 40][..]].concat()),
  ] {
    assert_eq!(jpeg_size(&bytes), None, "{what}");
    assert!(check(&bytes).is_err(), "{what}");
  }
  let mut no_height = j.clone();
  no_height[at + 5..at + 7].fill(0);
  assert_eq!(jpeg_size(&no_height), None);
  // Cut anywhere, and any byte of the header changed: an answer, never a panic.
  for n in 0..j.len() {
    let _ = jpeg_size(&j[..n]);
  }
  for i in 0..at + 20 {
    for v in [0x00, 0x01, 0x7f, 0xff] {
      let mut b = j.clone();
      b[i] = v;
      let _ = jpeg_size(&b);
    }
  }
}

#[test]
fn a_picture_must_be_within_the_limits() {
  let sized = |w: u16, h: u16| {
    let mut j = jpeg(64, 64);
    let at = frame_at(&j);
    j[at + 5..at + 7].copy_from_slice(&h.to_be_bytes());
    j[at + 7..at + 9].copy_from_slice(&w.to_be_bytes());
    j
  };
  for (w, h) in [(64, 64), (2048, 2048), (2048, 64)] {
    assert!(check(&sized(w, h)).is_ok(), "{w} x {h}");
  }
  for (w, h, why) in [
    (2049, 2048, "larger"),
    (2048, 2049, "larger"),
    (65535, 65535, "larger"),
    (63, 64, "smaller"),
    (64, 1, "smaller"),
  ] {
    let e = check(&sized(w, h)).unwrap_err().reason();
    assert!(e.contains(why), "{w} x {h}: {e}");
  }
  let mut big = jpeg(64, 64);
  big.resize(MAX_BYTES, 0);
  assert!(check(&big).is_ok());
  big.push(0);
  assert_eq!(check(&big).unwrap_err().reason(), TOO_MANY_BYTES);
}

#[test]
fn a_picture_is_read_by_a_cover_name_only() {
  let d = tempfile::tempdir().unwrap();
  let dir = dir(d.path());
  std::fs::create_dir_all(&dir).unwrap();
  let f = cover("Gym", 1, "00000000", false);
  let bytes = jpeg(64, 64);
  std::fs::write(dir.join(f.name()), &bytes).unwrap();
  std::fs::write(d.path().join("secret.jpg"), &bytes).unwrap();
  assert_eq!(picture(d.path(), &f.name()).unwrap(), bytes);
  let mix = cover("Gym", 1, "00000000", true);
  std::fs::write(dir.join(mix.name()), "Gym\n").unwrap();
  let gone = cover("Gym", 2, "00000000", false);
  for bad in ["../../secret.jpg", "secret.jpg", "", &mix.name(), &gone.name()] {
    assert!(picture(d.path(), bad).is_err(), "{bad}");
  }
  // A file that is no picture is an error, not bytes.
  std::fs::write(dir.join(f.name()), b"half").unwrap();
  assert!(picture(d.path(), &f.name()).is_err());
  std::fs::write(dir.join(f.name()), vec![0xff; MAX_BYTES + 1]).unwrap();
  assert!(picture(d.path(), &f.name()).is_err());
}

/// A file a sync has brought only in part has its head, and a web view would draw it half grey.
#[test]
fn a_picture_that_is_not_whole_cannot_be_read() {
  let d = tempfile::tempdir().unwrap();
  let dir = dir(d.path());
  std::fs::create_dir_all(&dir).unwrap();
  let f = cover("Gym", 1, "00000000", false);
  let at = dir.join(f.name());
  let whole = jpeg(200, 200);
  for part in [whole.len() * 2 / 5, whole.len() - 1, whole.len() - 2] {
    std::fs::write(&at, &whole[..part]).unwrap();
    let e = picture(d.path(), &f.name()).unwrap_err().reason();
    assert_eq!(e, "the picture is not whole", "{part}");
    // Some tools make a file its full length first.
    let mut padded = whole[..part].to_vec();
    padded.resize(whole.len(), 0);
    assert!(check(&padded).is_err(), "{part}");
  }
  // Whole again under the same name; zeros behind the end are no harm.
  std::fs::write(&at, &whole).unwrap();
  assert_eq!(picture(d.path(), &f.name()).unwrap(), whole);
  assert!(check(&[&whole[..], &[0; 9][..]].concat()).is_ok());
}

#[test]
fn a_playlist_is_found_in_any_case_and_whoever_wrote_it() {
  let d = tempfile::tempdir().unwrap();
  assert_eq!(playlist_on_disk(d.path(), "Gym").unwrap(), None);
  let dir = d.path().join(PLAYLISTS_DIR);
  std::fs::create_dir_all(dir.join("Folder.m3u8")).unwrap();
  for f in ["Road Trip.m3u8", "Old.m3u", "Cafe\u{301}.m3u8", "notes.txt"] {
    std::fs::write(dir.join(f), "#EXTM3U\n").unwrap();
  }
  for (name, want) in [
    ("Road Trip", Some("Road Trip")),
    ("road trip", Some("Road Trip")),
    ("OLD", Some("Old")),
    ("Caf\u{e9}", Some("Cafe\u{301}")),
    ("notes", None),
    ("Folder", None),
    ("Road", None),
    ("", None),
  ] {
    assert_eq!(playlist_on_disk(d.path(), name).unwrap().as_deref(), want, "{name}");
  }
}

/// The folder of covers is no playlist, and what lies in it is none either.
#[test]
fn the_list_of_playlists_does_not_mind_the_folder() {
  let d = tempfile::tempdir().unwrap();
  let dir = dir(d.path());
  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(dir.join(cover("Gym", 1, "00000000", false).name()), b"x").unwrap();
  std::fs::write(dir.join("odd.m3u8"), "#EXTM3U\n").unwrap();
  assert_eq!(crate::playlist::list(d.path()).unwrap(), vec![]);
  std::fs::write(d.path().join("_Playlists/_covers.m3u8"), "#EXTM3U\n").unwrap();
  assert_eq!(crate::playlist::list(d.path()).unwrap().len(), 1);
  assert!(crate::fs::scan(d.path()).unwrap().is_empty());
}

#[test]
fn the_gallery_marker_is_made_on_the_phone_only_and_once() {
  let d = tempfile::tempdir().unwrap();
  let lib = |platform| Library {
    root: d.path().to_path_buf(),
    device: DeviceId("d".into()),
    platform,
  };
  let marker = dir(d.path()).join(NOMEDIA);
  keep_out_of_gallery(&lib(Platform::Android));
  assert!(!marker.exists(), "no folder, no marker");
  std::fs::create_dir_all(dir(d.path())).unwrap();
  keep_out_of_gallery(&lib(Platform::Desktop));
  assert!(!marker.exists());
  keep_out_of_gallery(&lib(Platform::Android));
  assert_eq!(std::fs::read(&marker).unwrap(), b"");
  std::fs::write(&marker, b"theirs").unwrap();
  keep_out_of_gallery(&lib(Platform::Android));
  assert_eq!(std::fs::read(&marker).unwrap(), b"theirs");
  // Before a sync the folder is made with it, but never a library that is not there.
  let fresh = tempfile::tempdir().unwrap();
  before_sync(fresh.path());
  assert!(super::dir(fresh.path()).join(NOMEDIA).exists());
  before_sync(d.path());
  assert_eq!(std::fs::read(&marker).unwrap(), b"theirs");
  before_sync(&fresh.path().join("gone"));
  assert!(!fresh.path().join("gone").exists());
  // A manifest lists the covers, not the marker.
  let f = cover("Gym", 1, "00000000", false);
  std::fs::write(dir(d.path()).join(f.name()), b"x").unwrap();
  let files = crate::manifest::build(d.path()).unwrap().files;
  assert_eq!(files.len(), 1);
  assert_eq!(files[0].rel, f.rel().unwrap());
  assert!(!is_marker(&RelPath::new("_Playlists/.nomedia").unwrap()));
}
