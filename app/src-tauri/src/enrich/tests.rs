//! The host's half of "Enrich songs" over a generated library, with answers made here: nothing in these tests
//! reaches the network. What the engine makes of real answers is tested in the core.

use super::found::{
  apply, genre_texts_held, lacking, look_up, restore, Found, FoundSong, Lacking, Pick, Writing, YearWas, WORDS_GONE,
};
use super::switches::{Lookups, Permits};
use super::*;
use soundhood_core::enrich::{Clock, NetError, Reply, Request, Transport};
use soundhood_core::fixtures::{generate, FixtureSpec};
use soundhood_core::genres::GenreTag;
use soundhood_core::ingest::{enrichments_taken_back, SongLook};
use soundhood_core::tags;
use std::sync::atomic::AtomicUsize;

const ALL: Lookups = Lookups {
  on: true,
  musicbrainz: true,
  lrclib: true,
  new_downloads: true,
};

/// A clock on the real date that never waits.
#[derive(Default)]
struct NoWait(AtomicU64);

impl Clock for NoWait {
  fn now_ms(&self) -> u64 {
    self.0.load(Ordering::SeqCst)
  }
  fn unix(&self) -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(now.unwrap().as_secs()).unwrap()
  }
  fn sleep(&self, time: Duration) {
    self.0.fetch_add(time.as_millis().max(1) as u64, Ordering::SeqCst);
  }
}

type Answer = Result<Reply, NetError>;

struct Fake<F> {
  answer: F,
  asked: Arc<AtomicUsize>,
}

impl<F: Fn(&Request) -> Answer + Send + Sync> Transport for Fake<F> {
  fn get(&self, request: &Request) -> Answer {
    self.asked.fetch_add(1, Ordering::SeqCst);
    (self.answer)(request)
  }
}

fn reply(status: u16, body: serde_json::Value) -> Answer {
  Ok(Reply {
    status,
    content_type: "application/json".into(),
    retry_after: String::new(),
    body: body.to_string().into_bytes(),
  })
}

/// An open library whose songs may be looked up: the fixture library without its marker.
struct Bench {
  _tmp: tempfile::TempDir,
  core: Core,
  data: PathBuf,
  asked: Arc<AtomicUsize>,
}

/// What the made-up services know: every song, from 1998, on "An Album", with words.
fn knows_all(r: &Request) -> Answer {
  match r {
    Request::Recordings {
      title, artist, to_ms, ..
    } => reply(200, recordings(title, artist, length(*to_ms), 1998)),
    // "An Album" was voted rock, and so was whoever it is by.
    Request::ReleaseGroup { id } => reply(200, album(id, &[("hard rock", 6)], &[("rock", 9)])),
    Request::Artist { id } => reply(200, serde_json::json!({"id": id, "genres": voted(&[("rock", 9)])})),
    Request::LyricsGet {
      title, artist, seconds, ..
    } => reply(200, words(title, artist, *seconds)),
    Request::LyricsSearch { .. } => reply(200, serde_json::json!([])),
  }
}

fn voted(list: &[(&str, u32)]) -> serde_json::Value {
  list
    .iter()
    .map(|(name, count)| serde_json::json!({"name": name, "count": count}))
    .collect()
}

/// The album with this id, by the artist [`recordings`] gives it.
fn album(id: &str, votes: &[(&str, u32)], artists: &[(&str, u32)]) -> serde_json::Value {
  let n = u64::from_str_radix(&id[24..], 16).unwrap();
  let by = serde_json::json!({"id": uuid(n / 8 * 8 + 5), "name": "x", "genres": voted(artists)});
  serde_json::json!({
    "id": id, "first-release-date": "1998-01-01", "genres": voted(votes), "artist-credit": [{"name": "x", "artist": by}]
  })
}

/// The length of the song a question is about: lengths up to 30 s off are asked for with it.
fn length(to_ms: u64) -> u64 {
  to_ms - 30_000
}

fn uuid(n: u64) -> String {
  format!("00000000-0000-4000-8000-{n:012x}")
}

fn recordings(title: &str, artist: &str, length: u64, year: i32) -> serde_json::Value {
  let n = title
    .bytes()
    .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b.into()))
    & 0xffff_ffff;
  let release = |kind: &str, name: &str, at: u64| {
    serde_json::json!({
      "id": uuid(n * 8 + at), "title": name, "status": "Official", "date": format!("{year}-05-01"),
      "release-group": {"id": uuid(n * 8 + at + 2), "title": name, "primary-type": kind}
    })
  };
  serde_json::json!({"count": 1, "recordings": [{
    "id": uuid(n * 8), "title": title, "length": length,
    "artist-credit": [{"name": artist, "artist": {"id": uuid(n * 8 + 5), "name": artist}}],
    "releases": [release("Album", "An Album", 0), release("Single", title, 1)]
  }]})
}

fn words(title: &str, artist: &str, seconds: u64) -> serde_json::Value {
  serde_json::json!({
    "trackName": title, "artistName": artist, "albumName": "An Album", "duration": seconds,
    "instrumental": false, "plainLyrics": "One\nTwo", "syncedLyrics": "[00:01.00]One\n[00:02.00]Two"
  })
}

impl Bench {
  fn new() -> Bench {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("lib");
    let spec = FixtureSpec {
      tracks: 12,
      folders: 2,
      playlists: 1,
      messy: false,
    };
    generate(&root, &spec).unwrap();
    std::fs::remove_file(root.join(MARKER)).unwrap();
    let data = tmp.path().join("data");
    let (core, _) = Core::open(&root, &data, None).unwrap();
    for t in core.scan().unwrap() {
      // Arrived a while ago.
      let f = std::fs::OpenOptions::new().write(true).open(&t.path).unwrap();
      f.set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    }
    Bench {
      _tmp: tmp,
      core,
      data,
      asked: Arc::default(),
    }
  }

  fn cache(&self) -> Cache {
    Cache::open(&self.data, &self.core.lib.root).unwrap()
  }

  fn enricher(&self, allowed: Allowed, answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Enricher {
    self.enricher_over(self.cache(), allowed, answer)
  }

  fn enricher_over(
    &self,
    cache: Cache,
    allowed: Allowed,
    answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
  ) -> Enricher {
    let fake = Fake {
      answer,
      asked: self.asked.clone(),
    };
    Enricher::with_parts(allowed, Box::new(fake), Arc::new(NoWait::default()), cache)
  }

  /// A lookup of everything the library lacks.
  fn look_up(&self, ask: Ask, answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Found {
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = self.enricher(allowed, answer);
    let never = AtomicBool::new(false);
    look_up(&self.core, &enricher, ask, None, &never, &|_| {}).unwrap()
  }

  fn songs(&self) -> Vec<SongLook> {
    self.core.look_at_songs(None, &|_, _| {}, &|| false).unwrap().songs
  }

  /// A song of the library that has a title and an artist.
  fn song(&self) -> SongLook {
    let mut all = self.songs();
    all.retain(|s| !s.title.is_empty() && !s.artist.is_empty() && s.rel.file_name().ends_with(".m4a"));
    all.remove(0)
  }

  fn apply(&self, songs: &mut Vec<FoundSong>, picks: &[Pick]) -> Result<EnrichReport, String> {
    let writing = Writing {
      progress: &|_, _| {},
      stop: &|| false,
    };
    apply(
      &self.core,
      songs,
      picks,
      Some(&self.cache()),
      &EnrichOptions::default(),
      &writing,
    )
  }

  fn set_genre(&self, song: &SongLook, genre: &str) {
    use soundhood_core::ingest::tagwrite;
    let changes = soundhood_core::TagSet {
      genre: Some(genre.into()),
      ..Default::default()
    };
    let op = soundhood_core::ingest::Op::WriteTags {
      rel: song.rel.clone(),
      changes,
    };
    let r = tagwrite::apply(&self.core.lib, vec![op], &tagwrite::ApplyOptions::default());
    assert!(r.failed.is_empty(), "{:?}", r.failed);
  }

  fn set_year(&self, song: &SongLook, year: &str) {
    self.set_year_and_comment(song, year, None);
  }

  fn set_year_and_comment(&self, song: &SongLook, year: &str, comment: Option<&str>) {
    use soundhood_core::ingest::tagwrite;
    let changes = soundhood_core::TagSet {
      year: Some(year.into()),
      album: Some(String::new()),
      comment: comment.map(str::to_string),
      ..Default::default()
    };
    let op = soundhood_core::ingest::Op::WriteTags {
      rel: song.rel.clone(),
      changes,
    };
    let r = tagwrite::apply(&self.core.lib, vec![op], &tagwrite::ApplyOptions::default());
    assert!(r.failed.is_empty() && r.skipped.is_empty());
  }
}

fn pick(path: &str) -> Pick {
  Pick {
    path: path.into(),
    year: true,
    album: true,
    genre: true,
    lyrics: true,
    names: true,
  }
}

fn view_of<'a>(f: &'a FoundView, path: &str) -> &'a SongView {
  f.songs.iter().find(|s| s.path == path).unwrap()
}

#[test]
fn a_lookup_finds_what_is_missing_and_the_picks_are_written_as_one_change() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "1900");
  let real = |s: &SongLook| {
    matches!(
      soundhood_core::ingest::year_tag(&s.year),
      soundhood_core::ingest::YearTag::Real(_)
    )
  };
  let other = b.songs().into_iter().find(|s| real(s) && !s.title.is_empty()).unwrap();
  let found = b.look_up(Ask::missing(), knows_all);
  assert_eq!(found.ended.stopped, None);
  assert_eq!(found.ended.total, 12);
  let view = found.view();
  let s = view_of(&view, song.rel.as_str());
  let y = s.year.as_ref().unwrap();
  assert_eq!(
    (y.year, y.was, y.had.as_str(), y.sure),
    (1998, YearWas::NotReal, "1900", true)
  );
  assert!(!y.why.is_empty());
  assert_eq!(s.album.as_ref().unwrap().album, "An Album");
  assert!(s.lyrics.as_ref().unwrap().timed);
  // A song that has a real year is not asked about it.
  assert!(view_of(&view, other.rel.as_str()).year.is_none());
  // The page gets no words, and the pending note holds none.
  let wire = serde_json::to_string(&view).unwrap();
  assert!(!wire.contains("One") && wire.contains("\"not_real\""));
  write_pending(&b.core, &found.ask);
  assert!(!std::fs::read_to_string(pending_file(&b.core)).unwrap().contains("One"));
  assert_eq!(read_pending(&b.core), Some(Ask::missing()));

  let mut songs = found.songs.clone();
  assert_eq!(b.apply(&mut songs, &[]).unwrap_err(), "Nothing is chosen to write");
  let elsewhere = pick("not/found.mp3");
  assert!(b.apply(&mut songs, &[elsewhere]).is_err(), "only what the lookup found");
  let r = b.apply(&mut songs, &[pick(song.rel.as_str())]).unwrap();
  assert_eq!(r.enriched.len(), 1);
  let now = tags::read(&b.core.lib.abs(&song.rel)).unwrap();
  assert_eq!((now.year.as_str(), now.album.as_str()), ("1998", "An Album"));
  let lrc = b.core.lib.abs(&song.rel).with_extension("lrc");
  assert!(std::fs::read_to_string(&lrc)
    .unwrap()
    .starts_with("[re:lrclib.net]\n[00:01.00]One"));
  assert!(
    songs.iter().all(|s| s.path() != song.rel.as_str()),
    "done: out of the list"
  );
  assert_eq!(songs.len(), found.songs.len() - 1);
  let last = b.core.last_enrich().unwrap().unwrap();
  assert_eq!((last.batch, last.count), (r.report.batch.clone(), 1));
  b.core.undo_batch(&r.report.batch).unwrap();
  assert!(!lrc.exists());
  assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap().year, "1900");
}

/// The results survive a restart without being stored: they are read again from the engine's cache.
#[test]
fn results_are_there_after_a_restart_without_asking_anyone() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "");
  let found = b.look_up(Ask::missing(), knows_all);
  let asked = b.asked.load(Ordering::SeqCst);
  let again = restore(&b.cache(), found.ask, &b.songs());
  assert!(again.ended.restored && !again.songs.is_empty());
  assert_eq!(again.songs, found.songs);
  assert_eq!(b.asked.load(Ordering::SeqCst), asked);
  // A second lookup asks for nothing either.
  let second = b.look_up(Ask::missing(), |_| panic!("everything is known"));
  assert_eq!(second.songs, found.songs);
  // A song that changed meanwhile is another question: nothing is known about it.
  let renamed = soundhood_core::TagSet {
    title: Some("Another Title".into()),
    ..Default::default()
  };
  let op = soundhood_core::ingest::Op::WriteTags {
    rel: song.rel.clone(),
    changes: renamed,
  };
  let opts = soundhood_core::ingest::ApplyOptions::default();
  soundhood_core::ingest::tagwrite::apply(&b.core.lib, vec![op], &opts);
  let later = restore(&b.cache(), found.ask, &b.songs());
  assert!(later.songs.iter().all(|s| s.path() != song.rel.as_str()));
  // Without the cache the words are gone, and said to be.
  let mut songs = found.songs.clone();
  let target = songs
    .iter()
    .find(|s| s.path() != song.rel.as_str())
    .unwrap()
    .path()
    .to_string();
  let words_only = Pick {
    year: false,
    album: false,
    genre: false,
    ..pick(&target)
  };
  let writing = Writing {
    progress: &|_, _| {},
    stop: &|| false,
  };
  let opts = EnrichOptions::default();
  let empty = Cache::in_memory().unwrap();
  let r = apply(&b.core, &mut songs, &[words_only], Some(&empty), &opts, &writing).unwrap();
  assert!(r.enriched.is_empty());
  assert_eq!(r.report.skipped[0].reason, WORDS_GONE);
}

#[test]
fn another_year_and_an_unclear_one_are_only_written_when_they_are_picked() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "2010");
  let ask = Ask {
    years: true,
    recheck_years: true,
    ..Ask::default()
  };
  let found = b.look_up(ask, knows_all);
  let view = found.view();
  let y = view_of(&view, song.rel.as_str()).year.as_ref().unwrap();
  assert_eq!((y.year, y.was, y.had.as_str()), (1998, YearWas::Differs, "2010"));
  // Never by itself.
  let alone: Vec<FoundSong> = found.songs.iter().cloned().filter_map(FoundSong::only_sure).collect();
  assert!(alone.iter().all(|s| s.path() != song.rel.as_str()));
  let mut songs = found.songs.clone();
  let r = b.apply(&mut songs, &[pick(song.rel.as_str())]).unwrap();
  assert_eq!(r.enriched[0].year, Some(1998));
  assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap().year, "1998");

  b.set_year(&song, "long ago");
  let found = b.look_up(
    Ask {
      years: true,
      ..Ask::default()
    },
    knows_all,
  );
  let view = found.view();
  let y = view_of(&view, song.rel.as_str()).year.as_ref().unwrap();
  assert_eq!((y.was, y.had.as_str()), (YearWas::Unclear, "long ago"));
  assert!(found
    .songs
    .into_iter()
    .filter_map(FoundSong::only_sure)
    .all(|s| s.path() != song.rel.as_str()));
}

/// A song of the app's own downloader carries the day its video was put online as its date, and the link as its
/// comment: that year is not the user's. It is proposed for a look, never ticked, and Undo puts the date back as it
/// was. A new download gets the found year by itself, when the answer is certain.
#[test]
fn the_day_a_download_was_put_online_is_no_year_of_the_users() {
  const LINK: &str = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
  let b = Bench::new();
  let song = b.song();
  let path = song.rel.as_str();
  let years = Ask {
    years: true,
    ..Ask::default()
  };
  let of = |f: &Found| f.view().songs.into_iter().find(|s| s.path == path).and_then(|s| s.year);
  b.set_year_and_comment(&song, "20190301", Some(LINK));
  let found = b.look_up(years, knows_all);
  let y = of(&found).unwrap();
  assert_eq!(
    (y.year, y.was, y.had.as_str(), y.sure),
    (1998, YearWas::Upload, "20190301", true)
  );
  assert_eq!(serde_json::to_value(y.was).unwrap(), "upload");
  let l = lacking(&[b.songs().into_iter().find(|s| s.rel == song.rel).unwrap()], None);
  assert!(l[0].year, "its year is looked up");
  let mut songs = found.songs.clone();
  let r = b.apply(&mut songs, &[pick(path)]).unwrap();
  assert_eq!(r.enriched[0].year, Some(1998));
  b.core.undo_batch(&r.report.batch).unwrap();
  assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap().year, "20190301");

  // The same date on a song of the user's own (no link), and a year as a user writes it: theirs.
  for (year, comment) in [("20190301", ""), ("2019", LINK), ("2019-03-01", LINK)] {
    b.set_year_and_comment(&song, year, Some(comment));
    assert!(of(&b.look_up(years, knows_all)).is_none(), "{year} {comment}");
  }
  // The answer is the year it has: nothing to say.
  b.set_year_and_comment(&song, "19980301", Some(LINK));
  assert!(of(&b.look_up(years, knows_all)).is_none());

  // A new download, the link in it or not.
  let never = AtomicBool::new(false);
  for (year, want) in [
    ("20190301", Some(YearWas::Upload)),
    ("2019", None),
    ("2019-03-01", None),
  ] {
    let b = Bench::new();
    let song = b.song();
    b.set_year(&song, year);
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = b.enricher(allowed, knows_all);
    let paths = [b.core.lib.abs(&song.rel).to_string_lossy().into_owned()];
    let found = look_up_files(&b.core, &enricher, &paths, &never).unwrap();
    let got = found.songs[0].view().year.map(|y| y.was);
    assert_eq!(got, want, "{year}");
    let mut songs = found.songs;
    let r = b.apply(&mut songs, &[pick(song.rel.as_str())]).unwrap();
    assert_eq!(r.enriched[0].year, want.map(|_| 1998), "{year}");
    b.core.undo_batch(&r.report.batch).unwrap();
    assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap().year, year);
  }

  // A video a little off in length still gets it. No more than likely: nothing is written by itself.
  for (comment, want) in [("", Some(1998)), ("another take", None)] {
    let b = Bench::new();
    let song = b.song();
    b.set_year(&song, "20190301");
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = b.enricher(allowed, move |r| match r {
      Request::Recordings {
        title, artist, to_ms, ..
      } => {
        let mut found = recordings(title, artist, length(*to_ms) + 3000, 1998);
        found["recordings"][0]["disambiguation"] = comment.into();
        reply(200, found)
      }
      Request::ReleaseGroup { .. } => knows_all(r),
      _ => reply(404, serde_json::json!({})),
    });
    let paths = [b.core.lib.abs(&song.rel).to_string_lossy().into_owned()];
    let found = look_up_files(&b.core, &enricher, &paths, &never).unwrap().view();
    let year = found.songs.first().and_then(|s| s.year.as_ref()).map(|y| y.year);
    assert_eq!(year, want, "{comment}");
  }
}

/// A year or an album the file holds and the app does not read whole counts as there: nobody is asked about it, and
/// it is in no list, not even with "Also show years that differ".
#[test]
fn what_the_file_holds_unread_is_never_asked_about() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "1900");
  let abs = b.core.lib.abs(&song.rel);
  // The year stored as another kind of data, as some programs do: other players show it.
  let mut bytes = std::fs::read(&abs).unwrap();
  let at = bytes.windows(4).position(|w| w == b"\xa9day").unwrap();
  assert_eq!(&bytes[at + 8..at + 12], b"data");
  bytes[at + 15] = 0;
  std::fs::write(&abs, &bytes).unwrap();
  let f = std::fs::OpenOptions::new().write(true).open(&abs).unwrap();
  f.set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
    .unwrap();
  let now = b.songs().into_iter().find(|s| s.rel == song.rel).unwrap();
  assert!(now.year.is_empty() && now.year_held && !now.album_held);
  let only = [song.rel.clone()];
  let years = Ask {
    years: true,
    recheck_years: true,
    ..Ask::default()
  };
  let never = AtomicBool::new(false);
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let quiet = b.enricher(allowed, |_| panic!("nobody is asked"));
  let found = look_up(&b.core, &quiet, years, Some(&only), &never, &|_| {}).unwrap();
  assert!(found.songs.is_empty() && found.ended.complete == 1);
  assert!(!lacking(std::slice::from_ref(&now), None)[0].year);
  // With its album missing the song is asked about, and only the album comes of it.
  let found = b.look_up(Ask { albums: true, ..years }, knows_all);
  let view = found.view();
  let s = view_of(&view, song.rel.as_str());
  assert!(s.year.is_none() && s.album.is_some());
}

/// Undone once, a song is not enriched by itself again: not as another download's file, not by what still waited.
#[test]
fn what_the_user_took_back_is_not_enriched_by_itself_again() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "");
  let never = AtomicBool::new(false);
  let abs = b.core.lib.abs(&song.rel).to_string_lossy().into_owned();
  let look = || {
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = b.enricher(allowed, knows_all);
    look_up_files(&b.core, &enricher, std::slice::from_ref(&abs), &never).unwrap()
  };
  let mut songs = look().songs;
  let picks = [pick(song.rel.as_str())];
  assert_eq!(still_wanted(&b.core, &picks).unwrap().len(), 1);
  let words_only = Pick {
    year: false,
    album: false,
    genre: false,
    ..picks[0].clone()
  };
  let r = b.apply(&mut songs, &[words_only]).unwrap();
  b.core.undo_batch(&r.report.batch).unwrap();
  assert!(enrichments_taken_back(&b.core.lib).unwrap().has(&song.rel));
  assert!(look().songs.is_empty(), "the cache knows it all, and the user said no");
  assert!(
    still_wanted(&b.core, &picks).unwrap().is_empty(),
    "its year was still to come"
  );
  // The user's own lookup finds it as ever.
  let found = b.look_up(Ask::missing(), knows_all);
  assert!(found.songs.iter().any(|s| s.path() == song.rel.as_str()));
}

/// What was not ticked is still there after a restart, also when the album, which is part of the question, was.
#[test]
fn what_is_left_of_a_song_outlives_a_restart() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "");
  let mut found = b.look_up(Ask::missing(), knows_all);
  let no_words = Pick {
    lyrics: false,
    ..pick(song.rel.as_str())
  };
  let r = b.apply(&mut found.songs, &[no_words]).unwrap();
  assert!(r.enriched[0].album.is_some());
  let asked = b.asked.load(Ordering::SeqCst);
  let mut again = restore(&b.cache(), found.ask, &b.songs());
  let view = again.view();
  let s = view_of(&view, song.rel.as_str());
  assert!(s.year.is_none() && s.album.is_none() && s.lyrics.is_some());
  let r = b.apply(&mut again.songs, &[pick(song.rel.as_str())]).unwrap();
  assert!(r.enriched[0].lyrics.is_some());
  assert_eq!(b.asked.load(Ordering::SeqCst), asked);
}

/// Another library was opened while a lookup ran: the new one's lookup ends the old one and waits for it.
#[test]
fn the_lookup_of_another_library_gives_its_turn_up() {
  let lookup = Arc::new(Mutex::new(Lookup::default()));
  let cancel = Arc::new(AtomicBool::new(false));
  let soon = Duration::from_secs(20);
  take_turn(&lookup, &cancel, "a", soon).unwrap();
  assert_eq!(take_turn(&lookup, &cancel, "a", soon).unwrap_err(), RUNNING);
  assert!(
    !cancel.load(Ordering::SeqCst),
    "its own lookup is not stopped by a second press"
  );
  let (theirs, stop) = (lookup.clone(), cancel.clone());
  let old = std::thread::spawn(move || {
    while !stop.load(Ordering::SeqCst) {
      std::thread::sleep(Duration::from_millis(5));
    }
    lock(&theirs).running = None;
  });
  take_turn(&lookup, &cancel, "b", soon).unwrap();
  old.join().unwrap();
  assert_eq!(lock(&lookup).running.as_deref(), Some("b"));
  // One that does not end is not waited for forever.
  assert_eq!(
    take_turn(&lookup, &cancel, "c", Duration::from_millis(50)).unwrap_err(),
    RUNNING
  );
}

/// A year that would count as missing again is no answer.
#[test]
fn a_found_year_that_cannot_be_is_not_proposed() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "");
  for year in [1899, 2099] {
    let _ = std::fs::remove_file(b.data.join(soundhood_core::enrich::CACHE_FILE));
    let found = b.look_up(
      Ask {
        years: true,
        ..Ask::default()
      },
      move |r| match r {
        Request::Recordings {
          title, artist, to_ms, ..
        } => reply(200, recordings(title, artist, length(*to_ms), year)),
        _ => reply(
          200,
          serde_json::json!({"id": "x", "first-release-date": format!("{year}-01-01")}),
        ),
      },
    );
    assert!(found.songs.iter().all(|s| s.path() != song.rel.as_str()), "{year}");
  }
}

#[test]
fn offline_ends_at_once_with_a_reason_and_keeps_what_was_found() {
  let b = Bench::new();
  let found = b.look_up(Ask::missing(), |_| Err(NetError::Offline));
  let stopped = found.ended.stopped.unwrap();
  assert_eq!(stopped.code, StopCode::Offline);
  assert!(!stopped.text.is_empty() && found.songs.is_empty());
  assert!(found.ended.not_reached > 0);
}

/// The switch reaches a lookup that is under way: no further request.
#[test]
fn switching_off_ends_a_lookup_and_stop_does_too() {
  let b = Bench::new();
  let permits = Permits::default();
  let (allowed, _held) = permits.begin(|| ALL).unwrap();
  let asked = b.asked.clone();
  let turn_off = permits.clone();
  let enricher = b.enricher(allowed, move |r| {
    if asked.load(Ordering::SeqCst) == 3 {
      turn_off.changed(Lookups::default);
    }
    knows_all(r)
  });
  let never = AtomicBool::new(false);
  let found = look_up(&b.core, &enricher, Ask::missing(), None, &never, &|_| {}).unwrap();
  assert_eq!(found.ended.stopped.unwrap().code, StopCode::SwitchedOff);
  assert_eq!(b.asked.load(Ordering::SeqCst), 3);

  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let stop = Arc::new(AtomicBool::new(false));
  let (flag, asked) = (stop.clone(), b.asked.clone());
  let enricher = b.enricher(allowed, move |r| {
    if asked.load(Ordering::SeqCst) == 6 {
      flag.store(true, Ordering::SeqCst);
    }
    knows_all(r)
  });
  let steps = Mutex::new(Vec::new());
  let found = look_up(&b.core, &enricher, Ask::missing(), None, &stop, &|p| {
    steps.lock().unwrap().push(p)
  })
  .unwrap();
  assert_eq!(found.ended.stopped.unwrap().code, StopCode::Cancelled);
  let steps = steps.into_inner().unwrap();
  assert!(!steps[0].asking && steps.iter().any(|p| p.asking && p.done > 0));
  // Going on is cheap: what is known is not asked again, and nothing is lost.
  let rest = b.look_up(Ask::missing(), knows_all);
  assert!(rest.songs.len() >= found.songs.len());
  // Stopped before the first file was read.
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let enricher = b.enricher(allowed, |_| panic!("nothing is asked"));
  let found = look_up(
    &b.core,
    &enricher,
    Ask::missing(),
    None,
    &AtomicBool::new(true),
    &|_| {},
  )
  .unwrap();
  assert_eq!(found.ended.stopped.unwrap().code, StopCode::Cancelled);
}

#[test]
fn the_test_library_and_an_empty_choice_are_refused() {
  let b = Bench::new();
  assert_eq!(may_look_up(&b.core, &Ask::missing()), Ok(()));
  assert_eq!(may_look_up(&b.core, &Ask::default()), Err(NOTHING_ASKED.to_string()));
  std::fs::write(b.core.lib.root.join(MARKER), b"").unwrap();
  assert_eq!(may_look_up(&b.core, &Ask::missing()), Err(MADE_UP.to_string()));
  let args = |years, recheck| StartArgs {
    library_dir: String::new(),
    years,
    albums: false,
    genres: true,
    lyrics: true,
    names: false,
    recheck,
  };
  assert!(args(true, true).ask().recheck_years);
  assert!(!args(false, true).ask().recheck_years, "only with the years");
  assert!(args(false, false).ask().genres && Ask::missing().genres);
  let only_genres = Ask {
    genres: true,
    ..Ask::default()
  };
  std::fs::remove_file(b.core.lib.root.join(MARKER)).unwrap();
  assert_eq!(may_look_up(&b.core, &only_genres), Ok(()));
  // What an earlier version noted for a restart has no word of genres.
  let before = r#"{"years":true,"albums":false,"lyrics":true,"recheck_years":false}"#;
  std::fs::write(pending_file(&b.core), before).unwrap();
  assert_eq!(read_pending(&b.core).map(|a| (a.years, a.genres)), Some((true, false)));
}

/// New downloads: only what is sure, only these files, and only missing fields.
#[test]
fn new_downloads_get_only_what_is_sure() {
  let b = Bench::new();
  let (song, other) = {
    let s = b.song();
    let other = b
      .songs()
      .into_iter()
      .find(|x| x.rel != s.rel && !x.title.is_empty())
      .unwrap();
    (s, other)
  };
  b.set_year(&song, "");
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let enricher = b.enricher(allowed, knows_all);
  let abs = |s: &SongLook| b.core.lib.abs(&s.rel).to_string_lossy().into_owned();
  let outside = b.data.join("elsewhere.mp3").to_string_lossy().into_owned();
  let notes = b.core.lib.root.join("notes.txt").to_string_lossy().into_owned();
  let paths = [abs(&song), outside, notes];
  let never = AtomicBool::new(false);
  let found = look_up_files(&b.core, &enricher, &paths, &never).unwrap();
  assert_eq!(found.songs.len(), 1);
  assert_eq!(found.songs[0].path(), song.rel.as_str());
  let mut songs = found.songs.clone();
  let r = b.apply(&mut songs, &[pick(song.rel.as_str())]).unwrap();
  let got = &r.enriched[0];
  assert_eq!((got.year, got.album.as_deref()), (Some(1998), Some("An Album")));
  assert!(got.lyrics.is_some() && songs.is_empty());

  // A length 3 seconds off is no more than likely: nothing is written by itself.
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let enricher = b.enricher(allowed, |r| match r {
    Request::Recordings {
      title, artist, to_ms, ..
    } => reply(200, recordings(title, artist, length(*to_ms) + 3000, 1998)),
    Request::ReleaseGroup { .. } => knows_all(r),
    _ => reply(404, serde_json::json!({})),
  });
  b.set_year(&other, "");
  let found = look_up_files(&b.core, &enricher, &[abs(&other)], &never).unwrap();
  assert!(found.songs.is_empty());
  // Switched off just as the answers came in: none of them is used.
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let late = Arc::new(AtomicBool::new(false));
  let (flag, second) = (late.clone(), other.title.clone());
  let enricher = b.enricher_over(Cache::in_memory().unwrap(), allowed, move |r| {
    if matches!(r, Request::Recordings { title, .. } if *title == second) {
      flag.store(true, Ordering::SeqCst);
    }
    knows_all(r)
  });
  b.core.undo_batch(&r.report.batch).unwrap();
  let found = look_up_files(&b.core, &enricher, &[abs(&song), abs(&other)], &late).unwrap();
  assert!(late.load(Ordering::SeqCst), "the first song was found by then");
  assert!(found.songs.is_empty());
  assert_eq!(found.ended.stopped.unwrap().code, StopCode::SwitchedOff);
}

#[test]
fn songs_found_meanwhile_stay_when_others_are_written() {
  let b = Bench::new();
  let found = b.look_up(Ask::missing(), knows_all);
  assert!(found.songs.len() >= 3);
  let mut kept = HashMap::new();
  kept.insert("lib".to_string(), found.songs.clone());
  let picks = [pick(found.songs[0].path()), pick(found.songs[1].path())];
  // The first is done, the second is left (it was playing).
  keep_fresh(&mut kept, "lib".into(), vec![found.songs[1].clone()], &picks);
  let mut left: Vec<&str> = kept["lib"].iter().map(FoundSong::path).collect();
  left.sort_unstable();
  let mut want: Vec<&str> = found.songs[1..].iter().map(FoundSong::path).collect();
  want.sort_unstable();
  assert_eq!(left, want);
  keep_fresh(
    &mut kept,
    "lib".into(),
    Vec::new(),
    &found.songs.iter().map(|s| pick(s.path())).collect::<Vec<_>>(),
  );
  assert!(kept.is_empty());
}

#[test]
fn what_the_library_lacks_is_counted_by_combination() {
  let b = Bench::new();
  let song = b.song();
  b.set_year(&song, "1900");
  let all = lacking(&b.songs(), None);
  assert_eq!(all.iter().map(|l| l.songs).sum::<usize>(), 12);
  assert!(all.iter().all(|l| l.lyrics), "the fixture songs have no lyrics");
  let mine = all.iter().find(|l| l.year && l.album && l.lyrics).unwrap();
  assert!(mine.songs >= 1, "1900 is no year");
  // A text that must stay is no genre, and no song to look up.
  let mut songs = vec![song.clone(); 4];
  for (s, (held, tag)) in songs.iter_mut().zip([
    (true, GenreTag::Unclear),
    (true, GenreTag::Keywords),
    (true, GenreTag::Real),
    (false, GenreTag::Unclear),
  ]) {
    (s.genre_held, s.genre_tag) = (held, tag);
  }
  assert_eq!(genre_texts_held(&songs), 2);
  let asked: Vec<Lacking> = lacking(&songs, None);
  assert_eq!(asked.iter().filter(|l| l.genre).map(|l| l.songs).sum::<usize>(), 1);
}

const GENRES: Ask = Ask {
  years: false,
  albums: false,
  lyrics: false,
  genres: true,
  names: false,
  recheck_years: false,
};

const KEYWORDS: &str = "Some Band, Some Album, guitar mix, dj set, Some Place";

/// What counts as no genre is proposed and written, and one Undo brings each text back; a genre is never asked about.
#[test]
fn a_genre_goes_where_there_is_none_and_nowhere_else() {
  let b = Bench::new();
  let mut with_names = b.songs();
  with_names.retain(|s| !s.title.is_empty() && !s.artist.is_empty());
  let texts = ["", "Music", KEYWORDS, "Jazz", "Dungeon Swing", "Music; Rock"];
  let songs: Vec<SongLook> = with_names.into_iter().take(texts.len()).collect();
  assert_eq!(songs.len(), texts.len());
  for (s, text) in songs.iter().zip(texts) {
    b.set_genre(s, text);
  }
  let found = b.look_up(GENRES, knows_all);
  let view = found.view();
  assert!(view.genres && !view.years);
  let of = |i: usize| view.songs.iter().find(|s| s.path == songs[i].rel.as_str());
  for (i, was) in [(0, "missing"), (1, "placeholder"), (2, "keywords")] {
    let g = of(i).unwrap().genre.as_ref().unwrap();
    assert_eq!((g.genre.as_str(), g.had.as_str(), g.sure), ("Rock", texts[i], true));
    assert_eq!(serde_json::to_value(g.was).unwrap(), was);
    assert!(g.why.contains("votes on MusicBrainz"), "{}", g.why);
  }
  for (i, text) in texts.iter().enumerate().skip(3) {
    assert!(of(i).is_none(), "{text}");
  }
  assert_eq!(found.songs.len(), 3);
  // Certain, so a new download would get it by itself, also in place of a stand-in.
  assert_eq!(found.songs.iter().cloned().filter_map(FoundSong::only_sure).count(), 3);

  let mut left = found.songs.clone();
  let picks: Vec<Pick> = songs.iter().map(|s| pick(s.rel.as_str())).collect();
  let r = b.apply(&mut left, &picks).unwrap();
  assert!(left.is_empty());
  assert_eq!(r.enriched.len(), 3);
  assert!(r.enriched.iter().all(|e| e.genre.as_deref() == Some("Rock")));
  let wire = serde_json::to_value(&r).unwrap();
  assert_eq!(wire["enriched"][0]["genre"], "Rock");
  let genre = |s: &SongLook| tags::read(&b.core.lib.abs(&s.rel)).unwrap().genre;
  // The list of songs has it at once.
  let listed = |s: &SongLook| {
    let all = b.core.tracks().unwrap();
    let abs = b.core.lib.abs(&s.rel);
    let track = all.into_iter().find(|t| Path::new(&t.path) == abs).unwrap();
    track.genres
  };
  for s in &songs[..3] {
    assert_eq!((genre(s).as_str(), listed(s)), ("Rock", vec!["Rock".to_string()]));
  }
  assert!(b.look_up(GENRES, |_| panic!("nothing lacks a genre")).songs.is_empty());
  b.core.undo_batch(&r.report.batch).unwrap();
  for (s, text) in songs.iter().zip(texts) {
    assert_eq!(genre(s), text);
  }
  assert!(listed(&songs[1]).is_empty());
}

/// A text that is no genre, and a list of keywords that names another real one, wait for the user, however certain
/// the answer is. What names the same genre does not.
#[test]
fn a_text_that_may_mean_something_waits_for_the_user() {
  let b = Bench::new();
  let mut with_names = b.songs();
  with_names.retain(|s| !s.title.is_empty() && !s.artist.is_empty());
  let with = |more: &str| format!("Some Band, Some Album, guitar mix, dj set, {more}");
  let texts = [
    ("dj set".to_string(), "unclear", false, ""),
    ("Other".into(), "unclear", false, ""),
    ("Dungeon Swing; Moon Polka".into(), "unclear", false, ""),
    (
      with("deep house"),
      "keywords",
      false,
      " The list also names House & Techno.",
    ),
    (with("hard rock"), "keywords", true, ""),
  ];
  let songs: Vec<SongLook> = with_names.into_iter().take(texts.len()).collect();
  for (s, (text, ..)) in songs.iter().zip(&texts) {
    b.set_genre(s, text);
  }
  let mut found = b.look_up(GENRES, knows_all);
  let view = found.view();
  for (s, (text, was, sure, also)) in songs.iter().zip(&texts) {
    let g = view_of(&view, s.rel.as_str()).genre.as_ref().unwrap();
    assert_eq!(
      (g.genre.as_str(), g.had.as_str(), g.sure),
      ("Rock", text.as_str(), *sure)
    );
    assert_eq!(serde_json::to_value(g.was).unwrap(), *was, "{text}");
    assert!(
      g.why.ends_with(if also.is_empty() { "too." } else { also }),
      "{}",
      g.why
    );
  }
  let sure: Vec<FoundSong> = found.songs.iter().cloned().filter_map(FoundSong::only_sure).collect();
  assert_eq!(sure.len(), 1);
  // Ticked by the user, each is written, and one Undo brings the texts back.
  let picks: Vec<Pick> = songs.iter().map(|s| pick(s.rel.as_str())).collect();
  let r = b.apply(&mut found.songs, &picks).unwrap();
  assert_eq!(r.enriched.len(), texts.len(), "{:?}", r.report.skipped);
  b.core.undo_batch(&r.report.batch).unwrap();
  for (s, (text, ..)) in songs.iter().zip(&texts) {
    assert_eq!(tags::read(&b.core.lib.abs(&s.rel)).unwrap().genre, *text);
  }
}

/// A genre that is only likely is shown, and never written by itself.
#[test]
fn a_likely_genre_waits_for_the_user() {
  let b = Bench::new();
  let song = b.song();
  b.set_genre(&song, "");
  // Nobody voted for the song or its album.
  let found = b.look_up(GENRES, |r| match r {
    Request::ReleaseGroup { id } => reply(200, album(id, &[], &[("rock", 9)])),
    r => knows_all(r),
  });
  let view = found.view();
  let g = view_of(&view, song.rel.as_str()).genre.as_ref().unwrap();
  assert_eq!((g.genre.as_str(), g.sure), ("Rock", false));
  assert!(g.why.starts_with("From the artist, not this song"), "{}", g.why);
  assert!(found
    .songs
    .into_iter()
    .filter_map(FoundSong::only_sure)
    .next()
    .is_none());
}

/// A genre the user gave the song after the lookup stays.
#[test]
fn a_genre_given_meanwhile_stays() {
  let b = Bench::new();
  let song = b.song();
  b.set_genre(&song, "Music");
  let mut found = b.look_up(GENRES, knows_all);
  b.set_genre(&song, "Jazz");
  let r = b.apply(&mut found.songs, &[pick(song.rel.as_str())]).unwrap();
  assert!(r.enriched.is_empty());
  let reason = "the genre changed since the lookup, so it was left alone";
  assert_eq!(r.report.skipped[0].reason, reason);
  assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap().genre, "Jazz");
  assert!(found.songs.is_empty(), "nothing is left to offer");
}

/// The time is counted from what would really be asked: what is kept is not asked again, and the songs of an album
/// share one question.
#[test]
fn what_is_kept_is_counted_as_kept() {
  let b = Bench::new();
  let song = b.song();
  b.set_genre(&song, "");
  let mine = |cache: Option<&Cache>| {
    let now = b.songs().into_iter().find(|s| s.rel == song.rel).unwrap();
    lacking(&[now], cache)[0]
  };
  let l = mine(Some(&b.cache()));
  assert!(l.genre && !l.kept_genre && !l.kept_search && l.place == Some(0));
  b.look_up(GENRES, knows_all);
  let l = mine(Some(&b.cache()));
  assert!(l.genre && l.kept_genre && l.kept_search && !l.kept_lyrics);
  assert!(!mine(None).kept_search);
  let wire = serde_json::to_value(l).unwrap();
  assert_eq!((&wire["genre"], &wire["kept_search"]), (&true.into(), &true.into()));
  // Songs of one album by one artist have one number; songs without an album each their own.
  let all = lacking(&b.songs(), None);
  let places: std::collections::HashSet<usize> = all.iter().filter_map(|l| l.place).collect();
  let albums: std::collections::HashSet<(String, String)> = b
    .songs()
    .into_iter()
    .map(
      |s| match s.album.is_empty() || s.title.is_empty() || s.artist.is_empty() {
        true => (s.rel.to_string(), String::new()),
        false => (s.artist, s.album),
      },
    )
    .collect();
  assert!(
    places.len() <= albums.len() && places.len() >= 2,
    "{places:?} {albums:?}"
  );
}

#[test]
fn one_of_each_at_a_time_and_a_flag_is_given_back() {
  let flag = Arc::new(AtomicBool::new(false));
  let held = Flag::take(&flag, WRITING).unwrap();
  assert_eq!(Flag::take(&flag, WRITING).err().unwrap(), WRITING);
  drop(held);
  assert!(Flag::take(&flag, WRITING).is_ok());
}

fn not_found() -> Answer {
  reply(404, serde_json::json!({"code": 404, "name": "TrackNotFound"}))
}

/// LRCLIB knows nothing.
fn nobody(r: &Request, _secs: u64) -> Answer {
  match r {
    Request::LyricsSearch { .. } => reply(200, serde_json::json!([])),
    _ => not_found(),
  }
}

/// Found by searching only: never sure.
fn searched(r: &Request, secs: u64) -> Answer {
  match r {
    Request::LyricsSearch { title, artist } => reply(200, serde_json::json!([words(title, artist, secs)])),
    _ => not_found(),
  }
}

/// The Lyrics button of a song without lyrics: what an earlier lookup said, and a lookup of that song alone, which keeps
/// what fits, sure or not, and is written whatever an undo took back before: the user asked for it.
#[test]
fn one_songs_lyrics_are_looked_up_when_the_user_asks() {
  use super::found::facts;
  use super::one::{known, look_up_lyrics, LyricsKnown, Outcome};
  use soundhood_core::enrich::ReasonCode;
  let b = Bench::new();
  let song = b.song();
  let never = AtomicBool::new(false);
  let secs = song.duration_ms / 1000;
  let look = |answer: fn(&Request, u64) -> Answer| {
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = b.enricher(allowed, move |r| answer(r, secs));
    look_up_lyrics(&song, &enricher, &never)
  };
  assert_eq!(known(&song, Some(&b.cache())), LyricsKnown::default());
  let Outcome::None(none) = look(nobody) else {
    panic!("none")
  };
  assert_eq!(none.code, ReasonCode::NotKnown);
  assert_eq!(
    known(&song, Some(&b.cache())).none.map(|r| r.code),
    Some(ReasonCode::NotKnown)
  );
  // Believed for 30 days, unless the lyrics are forgotten, as the button's lookup does first.
  assert!(matches!(look(searched), Outcome::None(_)));
  b.cache().forget_lyrics(&facts(&song));
  assert_eq!(known(&song, Some(&b.cache())), LyricsKnown::default());
  let Outcome::Found(found) = look(searched) else {
    panic!("found")
  };
  let view = found.view();
  let lyrics = view.lyrics.as_ref().unwrap();
  assert!(!lyrics.sure && lyrics.timed);
  assert!(
    view.year.is_none() && view.album.is_none() && view.genre.is_none(),
    "the lyrics, nothing else"
  );
  let only = Pick {
    year: false,
    album: false,
    genre: false,
    ..pick(song.rel.as_str())
  };
  let lrc = b.core.lib.abs(&song.rel).with_extension("lrc");
  let r = b
    .apply(&mut vec![(*found).clone()], std::slice::from_ref(&only))
    .unwrap();
  assert!(lrc.exists() && r.enriched[0].lyrics.is_some());
  b.core.undo_batch(&r.report.batch).unwrap();
  assert!(!lrc.exists());
  assert!(enrichments_taken_back(&b.core.lib).unwrap().has(&song.rel));
  // Asked for again by hand: found in the cache, and written although the user took it back once.
  let asked = b.asked.load(Ordering::SeqCst);
  let Outcome::Found(again) = look(nobody) else {
    panic!("from the cache")
  };
  assert_eq!(b.asked.load(Ordering::SeqCst), asked);
  let r = b.apply(&mut vec![*again], &[only]).unwrap();
  assert!(lrc.exists() && r.enriched.len() == 1);
  // A song that has lyrics now is not asked about.
  let now = b
    .core
    .look_at_songs(Some(std::slice::from_ref(&song.rel)), &|_, _| {}, &|| false)
    .unwrap()
    .songs
    .remove(0);
  assert!(now.has_lyrics && known(&now, Some(&b.cache())).has);
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let enricher = b.enricher(allowed, |_| panic!("nothing is asked"));
  assert!(matches!(look_up_lyrics(&now, &enricher, &never), Outcome::Has));
  // Offline: said so.
  let other = b
    .songs()
    .into_iter()
    .find(|s| s.rel != song.rel && !s.has_lyrics && !s.title.is_empty() && !s.artist.is_empty())
    .unwrap();
  let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
  let enricher = b.enricher(allowed, |_| Err(NetError::Offline));
  let Outcome::Stopped(stop) = look_up_lyrics(&other, &enricher, &never) else {
    panic!("stopped")
  };
  assert_eq!(stop.code, StopCode::Offline);
}

/// A write after the button's lookup takes its song from that lookup's own place.
#[test]
fn a_write_says_where_its_songs_come_from() {
  let args = |fresh, one| ApplyArgs {
    library_dir: String::new(),
    picks: Vec::new(),
    fresh,
    playing: None,
    batch: None,
    one,
  };
  assert!(args(false, false).source() == Source::Library);
  assert!(args(true, false).source() == Source::Fresh);
  assert!(args(false, true).source() == Source::One && args(true, true).source() == Source::One);
  let wire: ApplyArgs =
    serde_json::from_value(serde_json::json!({"libraryDir": "x", "picks": [], "one": true})).unwrap();
  assert!(wire.source() == Source::One);
}

const UPLOADER: &str = "Some Uploader 77";
const VIDEO: &str = "Nell Ode - Glass";

/// The services know "Glass" by Nell Ode, 3 seconds shorter than the video, and nothing of the uploader.
fn knows_nell(r: &Request) -> Answer {
  match r {
    Request::Recordings {
      title, artist, to_ms, ..
    } if title == "Glass" && artist == "Nell Ode" => reply(200, recordings(title, artist, length(*to_ms) - 3000, 1998)),
    Request::Recordings { .. } => reply(200, serde_json::json!({"count": 0, "recordings": []})),
    Request::LyricsGet { artist, .. } if artist != "Nell Ode" => not_found(),
    _ => knows_all(r),
  }
}

impl Bench {
  /// Makes a song look as a video by somebody else leaves it.
  fn video(&self, n: usize) -> SongLook {
    use soundhood_core::ingest::tagwrite;
    let song = self.songs().into_iter().filter(|s| !s.title.is_empty()).nth(n).unwrap();
    let changes = soundhood_core::TagSet {
      title: Some(VIDEO.into()),
      artist: Some(UPLOADER.into()),
      album: Some(String::new()),
      genre: Some(String::new()),
      year: Some(String::new()),
      comment: Some("https://www.youtube.com/watch?v=AbCdEfGhIjK".into()),
      ..Default::default()
    };
    let op = soundhood_core::ingest::Op::WriteTags {
      rel: song.rel.clone(),
      changes,
    };
    // As a download leaves it: not typed by the user.
    let opts = tagwrite::ApplyOptions {
      source: "test".into(),
      ..Default::default()
    };
    let r = tagwrite::apply(&self.core.lib, vec![op], &opts);
    assert!(r.failed.is_empty() && r.skipped.is_empty());
    self.now(&song)
  }

  fn now(&self, song: &SongLook) -> SongLook {
    self.songs().into_iter().find(|s| s.rel == song.rel).unwrap()
  }

  fn new_files(&self, song: &SongLook, answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Found {
    let (allowed, _held) = Permits::default().begin(|| ALL).unwrap();
    let enricher = self.enricher(allowed, answer);
    let path = self.core.lib.abs(&song.rel).to_string_lossy().into_owned();
    look_up_files(&self.core, &enricher, &[path], &AtomicBool::new(false)).unwrap()
  }
}

/// A download by somebody else than its artist: one lookup, one change, one Undo, and no second try by itself.
#[test]
fn a_new_download_gets_its_artist_and_what_goes_with_it() {
  let b = Bench::new();
  let song = b.video(0);
  let was = tags::read(&b.core.lib.abs(&song.rel)).unwrap();
  let found = b.new_files(&song, knows_nell);
  assert!(found.names_right.is_empty());
  let view = found.view();
  let v = view_of(&view, song.rel.as_str());
  assert_eq!(
    (v.title.as_str(), v.artist.as_str()),
    (VIDEO, UPLOADER),
    "what it has now"
  );
  let names = v.names.as_ref().unwrap();
  assert_eq!(
    (names.title.as_str(), names.artist.as_str(), names.sure),
    ("Glass", "Nell Ode", true)
  );
  assert!(v.year.as_ref().unwrap().sure && v.genre.is_some() && v.lyrics.is_some());
  let wire = serde_json::to_value(v).unwrap();
  assert_eq!(
    (&wire["names"]["artist"], &wire["names"]["sure"]),
    (&"Nell Ode".into(), &true.into())
  );

  let mut songs = found.songs;
  let r = b.apply(&mut songs, &[pick(song.rel.as_str())]).unwrap();
  let got = &r.enriched[0];
  let wrote = got.names.as_ref().unwrap();
  assert_eq!((wrote.title.as_str(), wrote.artist.as_str()), ("Glass", "Nell Ode"));
  assert_eq!((got.year, got.album.as_deref()), (Some(1998), Some("An Album")));
  assert!(got.genre.is_some() && got.lyrics.is_some() && songs.is_empty());
  let asked = b.asked.load(Ordering::SeqCst);
  let again = b.look_up(Ask::missing(), knows_nell);
  assert!(
    !again.songs.iter().any(|s| s.path() == song.rel.as_str()),
    "nothing is left of it"
  );
  assert!(b.asked.load(Ordering::SeqCst) >= asked);

  b.core.undo_batch(&r.report.batch).unwrap();
  assert_eq!(tags::read(&b.core.lib.abs(&song.rel)).unwrap(), was);
  // Taken back: not by itself again, and the user may still ask.
  let found = b.new_files(&song, knows_nell);
  assert!(found.songs.iter().all(|s| s.path() != song.rel.as_str()) && found.names_right.is_empty());
  assert!(b.now(&song).offer.is_some());
}

#[test]
fn an_artist_nobody_confirms_is_not_written_and_one_who_is_right_is_named() {
  let b = Bench::new();
  let song = b.video(0);
  let none = |r: &Request| match r {
    Request::Recordings { .. } => reply(200, serde_json::json!({"count": 0, "recordings": []})),
    _ => not_found(),
  };
  let found = b.new_files(&song, none);
  assert!(found.songs.is_empty() && found.names_right.is_empty());
  // The uploader sings it too: it stays theirs, and the page may stop asking.
  let song = b.video(1);
  let found = b.new_files(&song, |r| match r {
    Request::Recordings {
      title, artist, to_ms, ..
    } if title == "Glass" => reply(200, recordings(title, artist, length(*to_ms), 1998)),
    Request::Recordings { .. } => reply(200, serde_json::json!({"count": 0, "recordings": []})),
    _ => not_found(),
  });
  assert_eq!(found.names_right, [song.rel.as_str()]);
  assert!(found.songs.iter().all(|s| s.view().names.is_none()));
}

/// The boxes are the user's: the rest can be written without the names and the names without the rest.
#[test]
fn names_and_the_rest_are_ticked_each_on_their_own() {
  let b = Bench::new();
  let (one, two) = (b.video(0), b.video(1));
  let found = b.look_up(Ask::missing(), knows_nell);
  assert!(found.view().names, "it was asked for");
  let mut songs = found.songs;
  let only = |song: &SongLook, names: bool| Pick {
    names,
    year: !names,
    album: false,
    genre: false,
    lyrics: !names,
    ..pick(song.rel.as_str())
  };
  let r = b.apply(&mut songs, &[only(&one, true), only(&two, false)]).unwrap();
  assert_eq!(r.enriched.len(), 2, "{:?}", r.report.skipped);
  let of = |song: &SongLook| r.enriched.iter().find(|e| e.path == song.rel.as_str()).unwrap();
  assert!(of(&one).names.is_some() && of(&one).year.is_none());
  assert!(of(&two).names.is_none() && of(&two).year == Some(1998) && of(&two).lyrics.is_some());
  // What was not ticked is still there, for the song as it is now.
  let left = |song: &SongLook| songs.iter().find(|s| s.path() == song.rel.as_str()).unwrap().view();
  let (first, second) = (left(&one), left(&two));
  assert_eq!((first.title.as_str(), first.artist.as_str()), ("Glass", "Nell Ode"));
  assert!(first.names.is_none() && first.year.is_some() && first.album.is_some() && first.lyrics.is_some());
  assert!(second.names.is_some() && second.year.is_none() && second.album.is_some());
  // A restart finds both again without a question.
  let asked = b.asked.load(Ordering::SeqCst);
  let again = restore(&b.cache(), Ask::missing(), &b.songs());
  let of = |song: &SongLook| {
    again
      .songs
      .iter()
      .find(|s| s.path() == song.rel.as_str())
      .unwrap()
      .view()
  };
  assert!(of(&one).names.is_none() && of(&one).year.is_some() && of(&one).lyrics.is_some());
  assert!(of(&two).names.is_some_and(|n| n.sure) && of(&two).album.is_some());
  assert_eq!(b.asked.load(Ordering::SeqCst), asked);
  // The rest of the first goes on as if it had always been called so.
  let mut songs = again.songs;
  let r = b
    .apply(&mut songs, &[pick(one.rel.as_str()), pick(two.rel.as_str())])
    .unwrap();
  assert_eq!(r.enriched.len(), 2, "{:?}", r.report.skipped);
  assert!(r.enriched.iter().all(|e| e.album.is_some()));
  let t = tags::read(&b.core.lib.abs(&two.rel)).unwrap();
  assert_eq!(
    (t.title.as_str(), t.artist.as_str(), t.year.as_str()),
    ("Glass", "Nell Ode", "1998")
  );
}

#[test]
fn songs_with_an_unclear_artist_are_counted() {
  let b = Bench::new();
  let song = b.video(0);
  let names = Ask {
    names: true,
    ..Ask::default()
  };
  assert_eq!(may_look_up(&b.core, &names), Ok(()));
  let mine = |cache: &Cache| lacking(&[b.now(&song)], Some(cache))[0];
  let l = mine(&b.cache());
  assert!(l.names && !l.kept_names);
  let found = b.look_up(names, knows_nell);
  assert_eq!((found.songs.len(), found.view().lyrics), (1, false));
  let l = mine(&b.cache());
  assert!(l.names && l.kept_names && l.kept_search && !l.kept_lyrics);
  let wire = serde_json::to_value(l).unwrap();
  assert_eq!((&wire["names"], &wire["kept_names"]), (&true.into(), &true.into()));
  // Right as it is, whatever its title looks like: not counted again.
  let right = b.video(1);
  let mine = |cache: &Cache| lacking(&[b.now(&right)], Some(cache))[0];
  assert!(mine(&b.cache()).names);
  b.look_up(names, |r| match r {
    Request::Recordings { title, artist, to_ms, .. } if title == "Glass" => {
      reply(200, recordings(title, artist, length(*to_ms), 1998))
    }
    Request::Recordings { .. } => reply(200, serde_json::json!({"count": 0, "recordings": []})),
    _ => not_found(),
  });
  let l = mine(&b.cache());
  assert!(!l.names && !l.kept_names);
  // Only the songs somebody else is offered for have it.
  let videos = [&song.rel, &right.rel];
  let rest: Vec<SongLook> = b.songs().into_iter().filter(|s| !videos.contains(&&s.rel)).collect();
  assert!(lacking(&rest, Some(&b.cache()))
    .iter()
    .all(|l| !l.names && !l.kept_names));
  // The page's words: a pick and a question without `names` mean no.
  let p: Pick = serde_json::from_value(serde_json::json!({"path": "a.mp3", "year": true})).unwrap();
  let a: StartArgs = serde_json::from_value(serde_json::json!({"library_dir": "x", "years": true})).unwrap();
  assert!(!p.names && !a.ask().names);
}
