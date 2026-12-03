//! Titles that came from a video, through the write path: what the clean-up's look proposes, the ticked ones written
//! in the same run as the extras and put back with them, and a download's own songs. Generated libraries only.

#[path = "writepath_support.rs"]
mod support;

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::{ItemKey, TagExt};
use soundhood_core::api::Core;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  clean_library, correct_new_titles, last_clean, new_titles, scan_extras, undo, CleanOptions, CleanReport,
  JournalEntry, Kind, NewTitles, Op, TitleChange, TitleProposal, DOWNLOAD_SOURCE, TITLES_SOURCE,
};
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags::{self, CleanKind, TagRead};
use soundhood_core::{fs, manifest};
use std::path::{Path, PathBuf};
use support::*;

const LINK: &str = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const FORMATS: [&str; 5] = ["m4a", "mp3", "flac", "opus", "ogg"];
const CHANGED: &str = "the title changed since the check, so it was left alone";

/// Writes tags the way another program would: not as the user's own edit.
fn set(lib: &Library, r: &RelPath, changes: TagSet) {
  let opts = ApplyOptions {
    source: "test".into(),
    ..ApplyOptions::default()
  };
  let op = Op::WriteTags {
    rel: r.clone(),
    changes,
  };
  let report = apply(lib, vec![op], &opts);
  assert_eq!(report.applied.len(), 1, "{}", show(&report));
  age(&lib.abs(r));
}

fn read(lib: &Library, r: &RelPath) -> TagRead {
  tags::read(&lib.abs(r)).unwrap()
}

/// Makes the song look as an ordinary music video leaves it. Its right title and artist.
fn video(lib: &Library, r: &RelPath) -> (String, String) {
  let t = read(lib, r);
  let changes = TagSet {
    title: Some(format!("{} - {}", t.artist, t.title)),
    comment: Some(LINK.into()),
    // An ID3v2 date is no eight digits.
    year: (!r.as_str().ends_with(".mp3")).then(|| "20240302".into()),
    album: (!t.album.is_empty()).then(String::new),
    ..TagSet::default()
  };
  set(lib, r, changes);
  (t.title, t.artist)
}

/// One video's song per format, and what each is rightly called.
fn videos(lib: &Library, fixture: &soundhood_core::fixtures::FixtureReport) -> Vec<(RelPath, String, String)> {
  let one = |x: &&str| {
    let r = track_with_ext(fixture, x);
    let (title, artist) = video(lib, &r);
    (r, title, artist)
  };
  FORMATS.iter().map(one).collect()
}

fn proposals(lib: &Library) -> Vec<TitleProposal> {
  scan_extras(lib, &|_, _| {}, &|| false).unwrap().titles
}

/// The kinds of extras a song holds, each once, in the order of the kinds.
fn extras_of(lib: &Library, r: &RelPath) -> Vec<CleanKind> {
  let mut kinds: Vec<CleanKind> = tags::extras(&lib.abs(r))
    .unwrap()
    .extras
    .iter()
    .map(|x| x.kind)
    .collect();
  kinds.sort();
  kinds.dedup();
  kinds
}

fn ticked(lib: &Library) -> Vec<TitleChange> {
  proposals(lib).iter().map(|p| p.change().unwrap()).collect()
}

fn run(lib: &Library, kinds: &[CleanKind], titles: Vec<TitleChange>) -> CleanReport {
  let opts = CleanOptions {
    kinds: kinds.to_vec(),
    titles,
    ..CleanOptions::default()
  };
  clean_library(lib, &opts, &|_, _| {}, &|| false).unwrap()
}

/// Every file that is no bookkeeping: names and bytes.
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

fn mine(lib: &Library, source: &str) -> Vec<JournalEntry> {
  entries(lib).into_iter().filter(|e| e.source == source).collect()
}

#[test]
fn the_look_proposes_titles_and_writes_nothing() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  assert_eq!(proposals(&lib), [], "the fixture's own titles are right");
  // But for the one that is a video's in the library with messy names.
  let (_m, messy, _) = fixture_lib(30, true);
  let found = proposals(&messy);
  assert_eq!((found.len(), found[0].certain), (1, true));
  assert_eq!(found[0].old_title, format!("{} (Official Music Video)", found[0].title));
  let songs = videos(&lib, &fixture);
  let before = everything(&lib.root);
  let got = proposals(&lib);
  assert_eq!(everything(&lib.root), before);
  assert_eq!(got.len(), songs.len(), "{got:?}");
  let mut want: Vec<TitleProposal> = songs
    .iter()
    .map(|(r, title, artist)| TitleProposal {
      path: r.to_string(),
      old_title: format!("{artist} - {title}"),
      old_artist: artist.clone(),
      title: title.clone(),
      artist: artist.clone(),
      certain: true,
      reason: "The artist is in the title too.".into(),
      kinds: extras_of(&lib, r),
    })
    .collect();
  assert!(want.iter().all(|p| p.kinds.contains(&CleanKind::Comment)), "the link");
  want.sort_by(|a, b| a.path.cmp(&b.path));
  assert_eq!(got, want);
  // Stopped: nothing is said, because all artists are needed to say it.
  let stopped = scan_extras(&lib, &|_, _| {}, &|| true).unwrap();
  assert!(stopped.stopped && stopped.titles.is_empty());
}

#[test]
fn titles_alone_are_one_change_in_every_format_and_undo_is_exact() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  // Lyrics beside a song stay with it: its file name does not change.
  let lyrics = rel(&format!("{}.lrc", songs[0].0.as_str().rsplit_once('.').unwrap().0));
  std::fs::write(lib.abs(&lyrics), "[00:01.00]One line\n").unwrap();
  let before = everything(&lib.root);
  let tags_before: Vec<TagRead> = songs.iter().map(|s| read(&lib, &s.0)).collect();
  let art: Vec<_> = songs.iter().map(|s| tags::cover_art(&lib.abs(&s.0)).unwrap()).collect();
  let r = run(&lib, &[], ticked(&lib));
  assert_eq!(r.titles.len(), 5, "{}", show(&r.report));
  assert_eq!((r.report.applied.len(), r.cleaned.len(), r.total), (5, 0, 5));
  assert!(r.report.skipped.is_empty() && r.report.failed.is_empty());
  for (((song, title, artist), was), art) in songs.iter().zip(&tags_before).zip(&art) {
    let mut want = was.clone();
    want.title = title.clone();
    assert_eq!(read(&lib, song), want, "{song}");
    assert_eq!(&want.artist, artist);
    assert_eq!(&tags::cover_art(&lib.abs(song)).unwrap(), art, "{song}");
  }
  // Nothing else was touched: names, playlists, lyrics, the other songs.
  let after = everything(&lib.root);
  for ((path, bytes), (now, new)) in before.iter().zip(&after) {
    assert_eq!(path, now);
    assert_eq!(
      bytes == new,
      !songs.iter().any(|s| lib.abs(&s.0) == *path),
      "{}",
      path.display()
    );
  }
  assert_eq!(before.len(), after.len());
  assert!(temps(&lib.root).is_empty() && proposals(&lib).is_empty());
  let own = mine(&lib, TITLES_SOURCE);
  assert_eq!(own.len(), 5);
  assert!(own
    .iter()
    .all(|e| e.committed && e.kind == Kind::Tags && e.batch == r.report.batch));

  let last = last_clean(&lib).unwrap().expect("the clean-up page offers it");
  assert_eq!((last.batch.as_str(), last.count), (r.report.batch.as_str(), 5));
  // In the words of the list, not of the file.
  let first = songs.iter().min_by_key(|s| s.0.as_str()).unwrap();
  assert_eq!(last.label, format!("Cleaned the title of {} and 4 more", first.1));
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, r.report.batch);
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 5, "{}", show(&u));
  for ((song, _, _), was) in songs.iter().zip(&tags_before) {
    assert_eq!(&read(&lib, song), was, "{song}");
  }
  // The same bytes too, in every one of these files.
  assert_eq!(everything(&lib.root), before);
  assert!(last_clean(&lib).unwrap().is_none());
  assert!(undo::undo_batch(&lib, &r.report.batch).is_err(), "undone already");
  // It is proposed again: an undo of the whole run says nothing about one title.
  assert_eq!(proposals(&lib).iter().filter(|p| p.certain).count(), 5);
}

#[test]
fn extras_and_titles_are_one_run_one_report_and_one_undo() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let before = everything(&lib.root);
  let titles = ticked(&lib);
  let steps = std::sync::Mutex::new(Vec::new());
  let opts = CleanOptions {
    kinds: CleanKind::ALL.to_vec(),
    titles,
    ..CleanOptions::default()
  };
  let r = clean_library(&lib, &opts, &|d, t| steps.lock().unwrap().push((d, t)), &|| false).unwrap();
  assert_eq!(steps.lock().unwrap().last(), Some(&(30, 30)));
  assert_eq!(r.titles.len(), 5, "{}", show(&r.report));
  assert!(r.cleaned.len() >= 5, "each has its link at least");
  for (song, ..) in &songs {
    assert!(r.cleaned.iter().any(|c| c.path == song.as_str()), "{song}");
  }
  // One row per song.
  let mut rows: Vec<&str> = r
    .report
    .applied
    .iter()
    .filter_map(|a| a.path_after.as_deref())
    .collect();
  let count = rows.len();
  rows.sort_unstable();
  rows.dedup();
  assert_eq!((rows.len(), count), (r.cleaned.len(), r.cleaned.len()));
  assert_eq!(r.nothing + r.cleaned.len(), 30);
  for (song, title, artist) in &songs {
    let t = read(&lib, song);
    assert_eq!((&t.title, &t.artist, t.comment.as_str()), (title, artist, ""), "{song}");
    // The title's change first, then the extras', in the same batch.
    let kinds: Vec<Kind> = entries(&lib)
      .iter()
      .filter(|e| e.batch == r.report.batch && e.path_after.as_ref() == Some(song))
      .map(|e| e.kind)
      .collect();
    assert_eq!(kinds, [Kind::Tags, Kind::Clean], "{song}");
  }
  let last = last_clean(&lib).unwrap().unwrap();
  assert_eq!(
    (last.batch.as_str(), last.count),
    (r.report.batch.as_str(), r.cleaned.len()),
    "songs, not entries"
  );
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().count, r.cleaned.len());

  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), r.cleaned.len(), "one row per song: {}", show(&u));
  assert!(u.skipped.is_empty() && u.failed.is_empty(), "{}", show(&u));
  assert_eq!(everything(&lib.root), before, "byte for byte");
  assert!(last_clean(&lib).unwrap().is_none());
}

/// A song that changed since keeps both its changes and is said once; the rest goes back, and later it can too.
#[test]
fn an_undo_that_could_not_do_all_goes_on_where_it_stopped() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let before = everything(&lib.root);
  let r = run(&lib, &CleanKind::ALL, ticked(&lib));
  let song = &songs[0].0;
  let cleaned = read_bytes(&lib, song);
  std::fs::write(lib.abs(song), [&cleaned[..], b"more"].concat()).unwrap();
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.skipped.len(), 1, "{}", show(&u));
  assert_eq!(
    (u.skipped[0].path.as_str(), u.skipped[0].reason.as_str()),
    (song.as_str(), "changed since, not undone")
  );
  assert_eq!(u.applied.len(), r.cleaned.len() - 1);
  std::fs::write(lib.abs(song), &cleaned).unwrap();
  age(&lib.abs(song));
  let left = last_clean(&lib).unwrap().expect("one song is left");
  assert_eq!((left.batch.as_str(), left.count), (r.report.batch.as_str(), 1));
  let u = undo::undo_batch(&lib, &r.report.batch).unwrap();
  assert_eq!(u.applied.len(), 1, "{}", show(&u));
  assert_eq!(everything(&lib.root), before);
}

#[test]
fn it_stops_after_a_song_and_goes_on() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  videos(&lib, &fixture);
  let before = everything(&lib.root);
  let opts = CleanOptions {
    titles: ticked(&lib),
    ..CleanOptions::default()
  };
  let asked = std::sync::atomic::AtomicUsize::new(0);
  let stop = || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2;
  let r = clean_library(&lib, &opts, &|_, _| {}, &stop).unwrap();
  assert_eq!((r.titles.len(), r.stopped, r.total), (2, true, 5));
  let rest = run(&lib, &[], ticked(&lib));
  assert_eq!(rest.titles.len(), 3);
  while let Some(last) = last_clean(&lib).unwrap() {
    undo::undo_batch(&lib, &last.batch).unwrap();
  }
  assert_eq!(everything(&lib.root), before);
}

/// As the page does it: the playing song is left out, then done alone in the same batch.
#[test]
fn the_song_that_plays_comes_last_in_the_same_batch() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let before = everything(&lib.root);
  let playing = songs[1].0.clone();
  let opts = CleanOptions {
    kinds: CleanKind::ALL.to_vec(),
    titles: ticked(&lib),
    protected: vec![playing.clone()],
    ..CleanOptions::default()
  };
  let first = clean_library(&lib, &opts, &|_, _| {}, &|| false).unwrap();
  let left: Vec<_> = first
    .report
    .skipped
    .iter()
    .filter(|s| s.path == playing.as_str())
    .collect();
  assert_eq!(left.len(), 1, "said once: {}", show(&first.report));
  assert_eq!(left[0].reason, "playing now");
  let more = CleanOptions {
    protected: Vec::new(),
    only: Some(vec![playing.clone()]),
    batch: Some(first.report.batch.clone()),
    ..opts
  };
  let second = clean_library(&lib, &more, &|_, _| {}, &|| false).unwrap();
  assert_eq!(
    (second.report.batch.as_str(), second.titles.len()),
    (first.report.batch.as_str(), 1)
  );
  assert_eq!(second.titles[0].path, playing.as_str());
  undo::undo_batch(&lib, &first.report.batch).unwrap();
  assert_eq!(everything(&lib.root), before);
}

#[test]
fn a_title_that_changed_since_the_look_is_left_alone() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let titles = ticked(&lib);
  let new = |title: &str| TagSet {
    title: Some(title.into()),
    ..TagSet::default()
  };
  set(&lib, &songs[0].0, new("Something Else"));
  let kept = read_bytes(&lib, &songs[0].0);
  let r = run(&lib, &[], titles.clone());
  assert_eq!(r.titles.len(), 4);
  assert_eq!(
    (r.report.skipped.len(), r.report.skipped[0].reason.as_str()),
    (1, CHANGED)
  );
  assert_eq!(read_bytes(&lib, &songs[0].0), kept);
  // An empty title is never written, whoever asks for it.
  let empty = TitleChange {
    title: " ".into(),
    old_title: "Something Else".into(),
    ..titles.iter().find(|t| t.rel == songs[0].0).unwrap().clone()
  };
  assert!(run(&lib, &[], vec![empty]).titles.is_empty());
  assert_eq!(read_bytes(&lib, &songs[0].0), kept);
  // A read-only and a vanished file.
  let gone = run(
    &lib,
    &[],
    vec![TitleChange {
      rel: rel("not there.m4a"),
      ..titles[0].clone()
    }],
  );
  assert_eq!((gone.titles.len(), gone.report.failed.len()), (0, 1));
}

/// Undo gives the same bytes back in every kind of MP3 tag; what the writer refuses stays as it is.
#[test]
fn odd_mp3_tags_go_back_byte_for_byte_or_are_left_alone() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let a = audio(&lib, &fixture);
  let change = |r: &RelPath| TitleChange {
    rel: r.clone(),
    old_title: read(&lib, r).title,
    old_artist: read(&lib, r).artist,
    title: "Song".into(),
    artist: "The Band".into(),
  };
  let mut v1 = [0u8; 128];
  v1[..3].copy_from_slice(b"TAG");
  v1[3..16].copy_from_slice(b"Band - Song 1");
  v1[33..37].copy_from_slice(b"Band");
  let wide: Vec<u8> = "\u{feff}Band - Song"
    .encode_utf16()
    .flat_map(u16::to_le_bytes)
    .collect();
  let band = || text(b"TPE1", "Band");
  for (name, bytes) in [
    ("v1 only", [&a[..], &v1].concat()),
    ("both", mp3_of(4, &[text(b"TIT2", "Band - Song"), band()], &a, &v1)),
    ("v2.3", mp3_of(3, &[text(b"TIT2", "Band - Song"), band()], &a, &v1)),
    ("spaces", mp3_of(4, &[text(b"TIT2", "Band - Song "), band()], &a, b"")),
    ("utf-16", mp3_of(3, &[frame(b"TIT2", 1, &wide), band()], &a, b"")),
    (
      "order",
      mp3_of(
        4,
        &[band(), text(b"COMM", "eng\0x"), text(b"TIT2", "Band - Song")],
        &a,
        &v1,
      ),
    ),
  ] {
    let r = put(&lib, &format!("{name}.mp3"), &bytes);
    let was = read(&lib, &r);
    assert!(was.title.starts_with("Band - Song") && was.artist == "Band", "{name}");
    let got = run(&lib, &[], vec![change(&r)]);
    assert_eq!(got.titles.len(), 1, "{name}: {}", show(&got.report));
    let now = read(&lib, &r);
    assert_eq!(
      (now.title.as_str(), now.artist.as_str()),
      ("Song", "The Band"),
      "{name}"
    );
    // An ID3v1 tag behind the audio stays as it is.
    assert!(!bytes.ends_with(&v1) || read_bytes(&lib, &r).ends_with(&v1), "{name}");
    let u = undo::undo_batch(&lib, &got.report.batch).unwrap();
    assert_eq!(u.applied.len(), 1, "{name}: {}", show(&u));
    assert!(read_bytes(&lib, &r) == bytes, "{name}");
  }
  let several = "this file has several title values; edit it in a tag editor so nothing is lost";
  let v22 = [&b"ID3\x02\0\0\0\0\0\x13TT2\0\0\x0d\0Band - Song 2"[..], &a].concat();
  for (name, bytes, reason) in [
    (
      "twice",
      mp3_of(4, &[text(b"TIT2", "Band - Song\0Other"), band()], &a, b""),
      Some(several),
    ),
    ("v2.2", v22, None),
  ] {
    let r = put(&lib, &format!("{name}.mp3"), &bytes);
    let got = run(&lib, &[], vec![change(&r)]);
    let why: Vec<&str> = got.report.skipped.iter().map(|s| s.reason.as_str()).collect();
    assert_eq!(
      (got.titles.len(), got.report.failed.len(), why.len()),
      (0, 0, 1),
      "{name}"
    );
    assert!(reason.is_none_or(|r| r == why[0]), "{name}: {why:?}");
    assert!(read_bytes(&lib, &r) == bytes, "{name}");
  }
}

/// An MP3 with an ID3v2 tag of `frames` alone.
fn mp3_of(major: u8, frames: &[(Vec<u8>, Vec<u8>)], audio: &[u8], after: &[u8]) -> Vec<u8> {
  let mut body = Vec::new();
  for (id, content) in frames {
    let n = u32::try_from(content.len()).unwrap();
    body.extend_from_slice(id);
    match major {
      4 => body.extend([21, 14, 7, 0].map(|s| ((n >> s) & 0x7f) as u8)),
      _ => body.extend_from_slice(&n.to_be_bytes()),
    }
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(content);
  }
  let mut out = vec![b'I', b'D', b'3', major, 0, 0];
  out.extend([21, 14, 7, 0].map(|s| ((body.len() >> s) & 0x7f) as u8));
  out.extend(body);
  out.extend_from_slice(audio);
  out.extend_from_slice(after);
  out
}

#[test]
fn what_the_user_typed_is_theirs() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let by_hand = |r: &RelPath, changes: TagSet| {
    let op = Op::WriteTags {
      rel: r.clone(),
      changes,
    };
    let report = apply(&lib, vec![op], &ApplyOptions::default());
    assert_eq!(report.applied.len(), 1, "{}", show(&report));
    age(&lib.abs(r));
    report.batch
  };
  let title = |t: &str| TagSet {
    title: Some(t.into()),
    ..TagSet::default()
  };
  let [m4a, mp3, flac, opus, ogg] = [0, 1, 2, 3, 4].map(|i| songs[i].0.clone());
  let typed = |i: usize| format!("{} - {} (typed)", songs[i].2, songs[i].1);
  // Typed, then moved: the edit moves along.
  by_hand(&m4a, title(&typed(0)));
  let report = apply(
    &lib,
    vec![Op::Move {
      rel: m4a.clone(),
      to_folder: "Elsewhere".into(),
    }],
    &ApplyOptions::default(),
  );
  assert_eq!(report.applied.len(), 1, "{}", show(&report));
  // Typed and undone, typed and written over since: no longer the user's.
  let batch = by_hand(&mp3, title(&typed(1)));
  undo::undo_batch(&lib, &batch).unwrap();
  age(&lib.abs(&mp3));
  by_hand(&flac, title(&typed(2)));
  set(&lib, &flac, title(&format!("{} - {}", songs[2].2, songs[2].1)));
  // Only the artist: the title can be shown, not more, and the artist stays.
  by_hand(
    &opus,
    TagSet {
      artist: Some(format!("{} Official", songs[3].2)),
      ..TagSet::default()
    },
  );
  let got = proposals(&lib);
  let of = |r: &RelPath| got.iter().find(|p| p.path == r.as_str());
  let moved = rel(&format!("Elsewhere/{}", m4a.file_name()));
  assert!(of(&m4a).is_none() && of(&moved).is_none(), "{got:?}");
  assert!(of(&mp3).is_some_and(|p| p.certain));
  assert!(of(&flac).is_some_and(|p| p.certain));
  let artist = of(&opus).expect("to check");
  assert_eq!(
    (artist.certain, &artist.title, &artist.artist, &artist.old_artist),
    (
      false,
      &songs[3].1,
      &artist.old_artist,
      &format!("{} Official", songs[3].2)
    )
  );
  assert!(of(&ogg).is_some_and(|p| p.certain));
  // A download that writes the same file again is nobody's edit, but this one was typed.
  let new = correct_with(&lib, &[moved, opus], &[]);
  assert!(new.titles.is_empty() && new.report.applied.is_empty());
}

fn correct(lib: &Library, files: &[RelPath]) -> NewTitles {
  let others: Vec<String> = fs::scan(&lib.root)
    .unwrap()
    .into_iter()
    .filter(|f| !files.contains(&f.rel))
    .map(|f| tags::read_lenient(&lib.abs(&f.rel)).artist)
    .collect();
  correct_with(lib, files, &others)
}

fn correct_with(lib: &Library, files: &[RelPath], others: &[String]) -> NewTitles {
  correct_new_titles(lib, &new_titles(lib, files, others).unwrap())
}

/// Right after the download: the files are seconds old, and only they are touched.
#[test]
fn a_downloads_own_songs_are_corrected_at_once() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let files: Vec<RelPath> = songs.iter().map(|s| s.0.clone()).collect();
  let others: Vec<(PathBuf, Vec<u8>)> = everything(&lib.root)
    .into_iter()
    .filter(|f| !files.iter().any(|r| lib.abs(r) == f.0))
    .collect();
  for r in &files {
    // As yt-dlp leaves it: written a moment ago.
    let bytes = read_bytes(&lib, r);
    std::fs::write(lib.abs(r), bytes).unwrap();
  }
  let was: Vec<TagRead> = files.iter().map(|r| read(&lib, r)).collect();
  let got = correct(&lib, &files);
  assert_eq!(got.titles.len(), 5, "{}", show(&got.report));
  for (song, title, artist) in &songs {
    let t = read(&lib, song);
    assert_eq!(
      (&t.title, &t.artist, t.comment.as_str()),
      (title, artist, LINK),
      "{song}"
    );
  }
  let now = everything(&lib.root);
  assert!(others.iter().all(|f| now.contains(f)), "no other file was touched");
  let own = mine(&lib, DOWNLOAD_SOURCE);
  assert!(own.len() == 5 && own.iter().all(|e| e.kind == Kind::Tags && e.committed));
  assert_eq!(own[0].label, format!("Corrected the title of {}", songs[0].1));
  // Again: nothing to do, nothing journaled.
  let again = correct(&lib, &files);
  assert!(again.titles.is_empty() && again.report.applied.is_empty() && again.report.skipped.is_empty());
  assert_eq!(mine(&lib, DOWNLOAD_SOURCE).len(), 5);
  // It is no clean-up, and it is in the history like any edit.
  assert!(last_clean(&lib).unwrap().is_none());
  assert_eq!(undo::last_change(&lib).unwrap().unwrap().batch, got.report.batch);
  let u = undo::undo_batch(&lib, &got.report.batch).unwrap();
  assert_eq!(u.applied.len(), 5, "{}", show(&u));
  for (r, was) in files.iter().zip(&was) {
    assert_eq!(&read(&lib, r), was);
  }
  // What was put back is not changed by itself again; the clean-up may still propose it.
  let after = correct(&lib, &files);
  assert!(after.titles.is_empty() && after.report.applied.is_empty());
  assert_eq!(proposals(&lib).len(), 5);
}

#[test]
fn a_download_changes_only_what_is_certain() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let song = track_with_ext(&fixture, "m4a");
  let known = read(&lib, &track_with_ext(&fixture, "mp3")).artist;
  let says = |title: &str, artist: &str| TagSet {
    title: Some(title.into()),
    artist: Some(artist.into()),
    album: Some(String::new()),
    comment: Some(LINK.into()),
    ..TagSet::default()
  };
  let uploader = "Some Uploader 77";
  // Nobody in the library: only to check, so nothing is written.
  set(&lib, &song, says("Nell Ode - Glass", uploader));
  assert!(correct(&lib, std::slice::from_ref(&song)).titles.is_empty());
  // An artist of other songs, and somebody whose first song this can be, in any order: the same.
  let others = [known.clone(), known.clone()];
  for (title, tag) in [
    (format!("Glass - {known}"), "Nightly Lyrics"),
    (format!("{known} - Glass"), "Nell Ode"),
    (format!("{known} - Glass (Nell Ode Version)"), "Nell Ode"),
    (format!("{known} - Glass by Nell Ode"), "Nightly Lyrics"),
  ] {
    set(&lib, &song, says(&title, tag));
    let got = correct_with(&lib, std::slice::from_ref(&song), &others);
    assert!(got.titles.is_empty(), "{title}");
  }
  // The tag is a channel's name, and the artist stands where it usually does.
  let uploader = "Nightly Lyrics";
  set(
    &lib,
    &song,
    says(&format!("{} - Glass", known.to_uppercase()), uploader),
  );
  let got = correct_with(&lib, std::slice::from_ref(&song), &others);
  assert_eq!(got.titles.len(), 1, "{}", show(&got.report));
  let t = read(&lib, &song);
  assert_eq!(
    (t.title.as_str(), &t.artist),
    ("Glass", &known),
    "written as the library writes it"
  );
  assert_eq!(
    (got.titles[0].old_artist.as_str(), got.titles[0].artist.as_str()),
    (uploader, known.as_str())
  );
  // A file that is no song, one that is not there and one outside are no trouble.
  std::fs::write(lib.abs(&rel("broken.m4a")), b"not a song").unwrap();
  let odd = correct(&lib, &[rel("broken.m4a"), rel("gone.m4a")]);
  assert!(odd.titles.is_empty() && odd.report.failed.is_empty() && odd.report.skipped.is_empty());
  assert!(correct(&lib, &[]).titles.is_empty());
}

/// A link shared again names a song that was there. yt-dlp writes its link and the video's title over the tags and keeps
/// the file's time; one without the link it did not write, and that one is no song of this download.
#[test]
fn a_song_the_download_did_not_write_is_left_alone() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let bought = track_with_ext(&fixture, "m4a");
  let written = track_with_ext(&fixture, "opus");
  let (title, _) = video(&lib, &written);
  let of = read(&lib, &bought);
  let raw = TagSet {
    title: Some(format!("{} - {}", of.artist, of.title)),
    comment: Some(String::new()),
    year: Some("1998".into()),
    ..TagSet::default()
  };
  set(&lib, &bought, raw);
  let before = read_bytes(&lib, &bought);
  let got = correct(&lib, &[bought.clone(), written.clone()]);
  let paths: Vec<&str> = got.titles.iter().map(|t| t.path.as_str()).collect();
  assert_eq!(paths, [written.as_str()]);
  assert_eq!(read(&lib, &written).title, title);
  assert!(read_bytes(&lib, &bought) == before);
}

/// "Enrich new downloads" writes into the same file seconds later. Undone newest first, all goes back.
#[test]
fn a_downloads_title_goes_back_also_after_an_enrichment_was_undone() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  for (song, title, artist) in &songs {
    let was = read(&lib, song);
    let got = correct(&lib, std::slice::from_ref(song));
    assert_eq!(got.titles.len(), 1, "{song}");
    let year = |y: &str| TagSet {
      year: Some(y.into()),
      ..TagSet::default()
    };
    set(&lib, song, year("1998"));
    set(&lib, song, year(&was.year));
    let u = undo::undo_batch(&lib, &got.report.batch).unwrap();
    assert_eq!(u.applied.len(), 1, "{song}: {}", show(&u));
    assert_eq!(read(&lib, song), was, "{song}");
    // What came after it stays.
    let again = correct_titles_of(&lib, song, &format!("{artist} - {title}"));
    set(&lib, song, year("1997"));
    let u = undo::undo_batch(&lib, &again).unwrap();
    assert_eq!(u.applied.len(), 1, "{song}: {}", show(&u));
    let now = read(&lib, song);
    assert_eq!((now.title, now.year.as_str()), (was.title.clone(), "1997"), "{song}");
    // The title was changed again: nothing is forced.
    let third = correct_titles_of(&lib, song, &was.title);
    set(
      &lib,
      song,
      TagSet {
        title: Some("Something Else".into()),
        ..TagSet::default()
      },
    );
    let u = undo::undo_batch(&lib, &third).unwrap();
    assert_eq!(
      (u.applied.len(), u.skipped[0].reason.as_str()),
      (0, "changed since, not undone")
    );
    assert_eq!(read(&lib, song).title, "Something Else");
  }
}

/// Writes "Song" over the title the way a download's own title is written.
fn correct_titles_of(lib: &Library, song: &RelPath, old: &str) -> String {
  let change = TitleChange {
    rel: song.clone(),
    old_title: old.to_string(),
    old_artist: read(lib, song).artist,
    title: "Song".into(),
    artist: read(lib, song).artist,
  };
  let got = correct_new_titles(lib, &[change]);
  assert_eq!(got.titles.len(), 1, "{song}: {}", show(&got.report));
  age(&lib.abs(song));
  got.report.batch
}

/// The clean-up takes the link out, and with it the only sign that the title can be a video's.
#[test]
fn titles_to_check_are_still_found_when_the_link_is_gone() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  let song = track_with_ext(&fixture, "m4a");
  set(
    &lib,
    &song,
    TagSet {
      title: Some("Nell Ode - Glass".into()),
      artist: Some("Nightly Tunes".into()),
      album: Some(String::new()),
      comment: Some(LINK.into()),
      year: Some("2011".into()),
      ..TagSet::default()
    },
  );
  let before = proposals(&lib);
  assert_eq!((before.len(), before[0].certain), (1, false), "{before:?}");
  run(&lib, &CleanKind::ALL, Vec::new());
  assert_eq!(read(&lib, &song).comment, "");
  let after = proposals(&lib);
  assert_eq!((after.len(), &after[0].title), (1, &before[0].title), "{after:?}");
  // Also when it was moved since.
  let op = Op::Move {
    rel: song.clone(),
    to_folder: "Elsewhere".into(),
  };
  let report = apply(&lib, vec![op], &ApplyOptions::default());
  assert_eq!(report.applied.len(), 1, "{}", show(&report));
  assert_eq!(proposals(&lib).len(), 1);
}

/// The list shows the new title at once, and nothing else about the song moves.
#[test]
fn the_index_has_the_new_title_at_once() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let app = tempfile::tempdir().unwrap();
  let (core, _) = Core::open(d.path(), app.path(), None).unwrap();
  let before = core.scan().unwrap();
  let song = &songs[0];
  let of = |list: &[soundhood_core::Track]| {
    list
      .iter()
      .find(|t| Path::new(&t.path) == lib.abs(&song.0))
      .unwrap()
      .clone()
  };
  let got = core.correct_new_titles(std::slice::from_ref(&song.0)).unwrap();
  assert_eq!(got.titles.len(), 1, "{}", show(&got.report));
  let now = of(&core.tracks().unwrap());
  let mut want = of(&before);
  want.title = song.1.clone();
  assert_eq!(now, want, "the place, the date added and the rest are as they were");
  let playlists = core.playlists().unwrap();
  core.undo_batch(&got.report.batch).unwrap();
  assert_eq!(of(&core.tracks().unwrap()), of(&before));
  // The same through the clean-up.
  let scan = core.clean_scan(&|_, _| {}, &|| false).unwrap();
  let opts = CleanOptions {
    kinds: CleanKind::ALL.to_vec(),
    titles: scan.titles.iter().map(|p| p.change().unwrap()).collect(),
    ..CleanOptions::default()
  };
  let r = core.clean_run(&opts, &|_, _| {}, &|| false).unwrap();
  assert_eq!(r.titles.len(), 5);
  for (song, title, _) in &songs {
    let t = core.tracks().unwrap();
    let t = t.iter().find(|t| Path::new(&t.path) == lib.abs(song)).unwrap();
    assert_eq!(&t.title, title);
  }
  assert_eq!(core.playlists().unwrap(), playlists);
  core.undo_batch(&r.report.batch).unwrap();
  assert_eq!(core.scan().unwrap(), before);
}

/// Songs the index has not seen yet keep the order they came in, corrected or not.
#[test]
fn a_new_songs_date_added_is_that_of_the_download() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let songs = videos(&lib, &fixture);
  let app = tempfile::tempdir().unwrap();
  let (plain, _) = Core::open(d.path(), app.path(), None).unwrap();
  let want = plain.scan().unwrap();
  let app = tempfile::tempdir().unwrap();
  let (core, _) = Core::open(d.path(), app.path(), None).unwrap();
  let files: Vec<RelPath> = songs.iter().map(|s| s.0.clone()).collect();
  assert_eq!(core.correct_new_titles(&files).unwrap().titles.len(), 5);
  let dates = |list: &[soundhood_core::Track]| -> Vec<(String, i64)> {
    list.iter().map(|t| (t.path.clone(), t.added_at)).collect()
  };
  assert_eq!(dates(&core.scan().unwrap()), dates(&want));
}

/// A song's other tags that repeat the title (sort names, lyrics) are somebody's own and stay.
#[test]
fn the_rest_of_a_songs_tags_stays() {
  let (_d, lib, fixture) = fixture_lib(30, false);
  for ext in FORMATS {
    let song = track_with_ext(&fixture, ext);
    video(&lib, &song);
    let abs = lib.abs(&song);
    let mut file = lofty::read_from_path(&abs).unwrap();
    let tag = file.primary_tag_mut().unwrap();
    let key = if ext == "mp3" {
      ItemKey::UnsyncLyrics
    } else {
      ItemKey::Lyrics
    };
    tag.insert_text(key, "One line".into());
    tag.insert_text(ItemKey::TrackTitleSortOrder, "Sorted so".into());
    tag.save_to_path(&abs, WriteOptions::default()).unwrap();
    age(&abs);
    let before = manifest::build(&lib.root).unwrap();
    let change = ticked(&lib).into_iter().find(|t| t.rel == song).unwrap();
    let r = run(&lib, &[], vec![change]);
    assert_eq!(r.titles.len(), 1, "{ext}: {}", show(&r.report));
    let file = lofty::read_from_path(&abs).unwrap();
    let tag = file.primary_tag().unwrap();
    assert_eq!(tag.get_string(ItemKey::TrackTitleSortOrder), Some("Sorted so"), "{ext}");
    assert_eq!(tags::lyrics(&abs).unwrap(), ["One line"], "{ext}");
    undo::undo_batch(&lib, &r.report.batch).unwrap();
    assert_eq!(manifest::build(&lib.root).unwrap(), before, "{ext}: byte for byte");
  }
}
