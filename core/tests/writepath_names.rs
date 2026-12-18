//! A title and an artist that were looked up, through the write path: what a look at the songs offers, the names written
//! with the rest of an enrichment as one change, and what is never offered. Generated libraries and made-up names only.

#[path = "writepath_support.rs"]
mod support;

use soundhood_core::api::Core;
use soundhood_core::ingest::tagwrite::{apply, ApplyOptions};
use soundhood_core::ingest::{
  enrich_songs, undo, EnrichOptions, EnrichReport, GenreWrite, JournalEntry, Kind, NewLyrics, Op, SongChange, SongLook,
  YearWrite, ENRICH_SOURCE,
};
use soundhood_core::model::{Library, RelPath, TagSet};
use soundhood_core::tags::{self, TagRead};
use soundhood_core::titles::Names;
use support::*;

const LINK: &str = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const FORMATS: [&str; 5] = ["m4a", "mp3", "flac", "opus", "ogg"];
const UPLOADER: &str = "Some Uploader 77";
const SONG_CHANGED: &str = "the song changed since the lookup, so it was left alone";

fn write(lib: &Library, r: &RelPath, changes: TagSet, source: &str) {
  let opts = ApplyOptions {
    source: source.into(),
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

/// Makes the song look as a video by somebody else leaves it.
fn video(lib: &Library, r: &RelPath, title: &str) {
  video_by(lib, r, title, UPLOADER);
}

fn video_by(lib: &Library, r: &RelPath, title: &str, uploader: &str) {
  let changes = TagSet {
    title: Some(title.into()),
    artist: Some(uploader.into()),
    album: Some(String::new()),
    genre: Some(String::new()),
    year: (!r.as_str().ends_with(".mp3")).then(|| "20240302".into()),
    comment: Some(LINK.into()),
    ..TagSet::default()
  };
  write(lib, r, changes, "test");
}

fn read(lib: &Library, r: &RelPath) -> TagRead {
  tags::read(&lib.abs(r)).unwrap()
}

fn core_of(dir: &std::path::Path, lib: &Library) -> Core {
  Core::open(&lib.root, &dir.join("data"), None).unwrap().0
}

/// The song in a look at the whole library, or (`new`) at a download's own files.
fn look(core: &Core, r: &RelPath, new: bool) -> SongLook {
  let only = new.then(|| std::slice::from_ref(r));
  let songs = core.look_at_songs(only, &|_, _| {}, &|| false).unwrap().songs;
  songs.into_iter().find(|s| s.rel == *r).expect("the song")
}

fn names(title: &str, artist: &str) -> Names {
  Names {
    title: title.into(),
    artist: artist.into(),
  }
}

/// What a song that is confirmed gets.
fn change(seen: SongLook) -> SongChange {
  SongChange {
    names: seen.offer.as_ref().map(|o| o.names.clone()),
    year: Some(YearWrite {
      year: 1998,
      replace: true,
    }),
    album: Some("The Long Field".into()),
    genre: Some(GenreWrite {
      genre: "Rock".into(),
      replace: false,
    }),
    lyrics: Some(NewLyrics::Plain("One\nTwo".into())),
    seen,
  }
}

fn run(lib: &Library, c: &SongChange) -> EnrichReport {
  let opts = EnrichOptions::default();
  enrich_songs(lib, std::slice::from_ref(c), &opts, &|_, _| {}, &|| false).unwrap()
}

fn tag_edits(lib: &Library) -> Vec<JournalEntry> {
  let own = |e: &JournalEntry| e.source == ENRICH_SOURCE && e.kind == Kind::Tags;
  entries(lib).into_iter().filter(own).collect()
}

#[test]
fn names_and_the_rest_are_one_entry_and_undo_gives_the_file_back() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let songs = FORMATS.map(|x| track_with_ext(&fixture, x));
  for (i, song) in songs.iter().enumerate() {
    // A channel with several songs here would count as an artist.
    video_by(&lib, song, "Nell Ode - Glass", &format!("Some Uploader 7{i}"));
  }
  let core = core_of(d.path(), &lib);
  let lib = &core.lib;
  for (i, song) in songs.iter().enumerate() {
    let was = read_bytes(lib, song);
    let seen = look(&core, song, true);
    assert!(seen.from_link, "{song}");
    assert_eq!(seen.offer.as_ref().unwrap().names, names("Glass", "Nell Ode"), "{song}");
    let r = run(lib, &change(seen));
    assert_eq!(r.enriched.len(), 1, "{song}: {}", show(&r.report));
    let got = &r.enriched[0];
    assert_eq!(got.names, Some(names("Glass", "Nell Ode")));
    assert_eq!((got.year, got.album.as_deref()), (Some(1998), Some("The Long Field")));
    assert!(
      got.lyrics.is_some() && r.report.skipped.is_empty(),
      "{}",
      show(&r.report)
    );
    let t = read(lib, song);
    assert_eq!((t.title.as_str(), t.artist.as_str()), ("Glass", "Nell Ode"));
    assert_eq!((t.year.as_str(), t.album.as_str()), ("1998", "The Long Field"));
    // One tag edit with everything in it.
    let edits = tag_edits(lib);
    assert_eq!(edits.len(), i + 1, "{song}");
    let wrote = edits[i].tags_after.clone().unwrap();
    assert!(wrote.title.is_some() && wrote.artist.is_some() && wrote.year.is_some() && wrote.album.is_some());
    age(&lib.abs(song));
    // A title of the app's is not one the user typed, and it is right: nobody else is offered.
    assert_eq!(look(&core, song, true).offer, None);
    let u = undo::undo_batch(lib, &r.report.batch).unwrap();
    assert!(u.failed.is_empty() && u.skipped.is_empty(), "{}", show(&u));
    assert!(read_bytes(lib, song) == was, "{song}: byte for byte");
    age(&lib.abs(song));
  }
  // Taken back: a download of the same file says and changes nothing by itself, the user's own look offers it again.
  let new = core.correct_new_titles(&songs).unwrap();
  assert!(new.titles.is_empty() && new.unsure.is_empty(), "{:?}", new.unsure);
  for song in &songs {
    assert!(core.enrichments_taken_back().unwrap().has(song));
    assert_eq!(look(&core, song, true).offer, None, "{song}");
    assert!(look(&core, song, false).offer.is_some(), "{song}");
  }
}

#[test]
fn an_enrichment_without_names_says_nothing_about_the_title() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let song = track_with_ext(&fixture, "m4a");
  video(&lib, &song, "Nell Ode - Glass");
  let core = core_of(d.path(), &lib);
  // The year of a song whose names were not ticked.
  let c = SongChange {
    names: None,
    ..change(look(&core, &song, false))
  };
  let r = run(&lib, &c);
  assert_eq!((r.enriched[0].names.clone(), r.enriched[0].year), (None, Some(1998)));
  assert_eq!(read(&lib, &song).title, "Nell Ode - Glass");
  age(&lib.abs(&song));
  undo::undo_batch(&lib, &r.report.batch).unwrap();
  // Its undo was not about the title, so that is still said.
  let new = core.correct_new_titles(std::slice::from_ref(&song)).unwrap();
  assert_eq!(new.unsure.len(), 1);
}

#[test]
fn a_song_that_got_another_title_or_artist_meanwhile_is_refused() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let song = track_with_ext(&fixture, "m4a");
  for (title, artist) in [(Some("Glass, the long one"), None), (None, Some("Juna Vale"))] {
    video(&lib, &song, "Nell Ode - Glass");
    let c = change(look(&core_of(d.path(), &lib), &song, false));
    assert!(c.names.is_some());
    let other = TagSet {
      title: title.map(String::from),
      artist: artist.map(String::from),
      ..TagSet::default()
    };
    write(&lib, &song, other, "test");
    let before = read_bytes(&lib, &song);
    let r = run(&lib, &c);
    assert!(r.enriched.is_empty(), "{:?}", r.enriched);
    let reasons: Vec<&str> = r.report.skipped.iter().map(|s| s.reason.as_str()).collect();
    assert_eq!(reasons, [SONG_CHANGED]);
    assert!(read_bytes(&lib, &song) == before);
  }
}

#[test]
fn what_the_user_typed_is_never_offered_another_artist() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let [title, artist, free] = ["m4a", "opus", "flac"].map(|x| track_with_ext(&fixture, x));
  for song in [&title, &artist, &free] {
    video(&lib, song, "Nell Ode - Glass");
  }
  let typed = |t: Option<&str>, a: Option<&str>| TagSet {
    title: t.map(String::from),
    artist: a.map(String::from),
    ..TagSet::default()
  };
  write(&lib, &title, typed(Some("Nell Ode - Glass 2"), None), "user");
  write(&lib, &artist, typed(None, Some("Juna Vale")), "user");
  let core = core_of(d.path(), &lib);
  for new in [true, false] {
    assert_eq!(look(&core, &title, new).offer, None);
    assert_eq!(look(&core, &artist, new).offer, None);
    assert!(look(&core, &free, new).offer.is_some());
  }
  let got = core.correct_new_titles(&[title, artist, free.clone()]).unwrap();
  let paths: Vec<&str> = got.unsure.iter().map(|u| u.path.as_str()).collect();
  assert_eq!(paths, [free.as_str()]);
}

#[test]
fn a_download_names_the_songs_that_may_be_somebody_elses_and_writes_nothing_for_them() {
  let (d, lib, fixture) = fixture_lib(30, false);
  let [plain, words, right] = ["m4a", "opus", "flac"].map(|x| track_with_ext(&fixture, x));
  video(&lib, &plain, "Nell Ode - Glass");
  video(&lib, &words, "Juna Vale - Cold River (Official Video)");
  let core = core_of(d.path(), &lib);
  let before = read_bytes(&lib, &plain);
  let got = core.correct_new_titles(&[plain.clone(), words.clone(), right]).unwrap();
  assert!(read_bytes(&lib, &plain) == before);
  // The video's words are certain to go, and who sings is said of the song without them.
  assert_eq!(got.titles.len(), 1);
  assert_eq!(read(&lib, &words).title, "Juna Vale - Cold River");
  let said: Vec<[&str; 5]> = got
    .unsure
    .iter()
    .map(|u| [&u.path, &u.old_title, &u.old_artist, &u.title, &u.artist].map(String::as_str))
    .collect();
  assert_eq!(
    said,
    [
      [plain.as_str(), "Nell Ode - Glass", UPLOADER, "Glass", "Nell Ode"],
      [
        words.as_str(),
        "Juna Vale - Cold River",
        UPLOADER,
        "Cold River",
        "Juna Vale"
      ],
    ]
  );
  assert!(got.unsure.iter().all(|u| !u.reason.is_empty()));
  let json = serde_json::to_value(&got).unwrap();
  assert_eq!(json["unsure"][0]["old_artist"], UPLOADER);
}
