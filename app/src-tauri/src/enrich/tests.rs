//! The host's half of "Enrich songs" over a generated library, with answers made here: nothing in these tests
//! reaches the network. What the engine makes of real answers is tested in the core.

use super::found::{apply, lacking, look_up, restore, Found, FoundSong, Pick, Writing, YearWas, WORDS_GONE};
use super::switches::{Lookups, Permits};
use super::*;
use soundhood_core::enrich::{Clock, NetError, Reply, Request, Transport};
use soundhood_core::fixtures::{generate, FixtureSpec};
use soundhood_core::ingest::SongLook;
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
    Request::ReleaseGroup { .. } => reply(200, serde_json::json!({"id": "x", "first-release-date": "1998-01-01"})),
    Request::LyricsGet {
      title, artist, seconds, ..
    } => reply(200, words(title, artist, *seconds)),
    Request::LyricsSearch { .. } => reply(200, serde_json::json!([])),
  }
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

  fn set_year(&self, song: &SongLook, year: &str) {
    use soundhood_core::ingest::tagwrite;
    let changes = soundhood_core::TagSet {
      year: Some(year.into()),
      album: Some(String::new()),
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
    lyrics: true,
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
    lyrics: true,
    recheck,
  };
  assert!(args(true, true).ask().recheck_years);
  assert!(!args(false, true).ask().recheck_years, "only with the years");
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
  let all = lacking(&b.songs());
  assert_eq!(all.iter().map(|l| l.songs).sum::<usize>(), 12);
  assert!(all.iter().all(|l| l.lyrics), "the fixture songs have no lyrics");
  let mine = all.iter().find(|l| l.year && l.album && l.lyrics).unwrap();
  assert!(mine.songs >= 1, "1900 is no year");
}

#[test]
fn one_of_each_at_a_time_and_a_flag_is_given_back() {
  let flag = Arc::new(AtomicBool::new(false));
  let held = Flag::take(&flag, WRITING).unwrap();
  assert_eq!(Flag::take(&flag, WRITING).err().unwrap(), WRITING);
  drop(held);
  assert!(Flag::take(&flag, WRITING).is_ok());
}
