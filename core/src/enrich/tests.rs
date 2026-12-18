//! Whole runs against recorded and hand-made answers. Nothing here reaches the network. The answers
//! in `fixtures/` were recorded on 2026-12-02 and cut down; lyrics in them are placeholder words.

use super::net::Gate;
use super::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod genres;
mod names;
mod review;

/// A clock that only moves when somebody sleeps. Past `cancel_at` it sets the flag.
#[derive(Default)]
struct TestClock {
  now: AtomicU64,
  days: AtomicU64,
  cancel_at: AtomicU64,
  cancel: AtomicBool,
}

impl Clock for TestClock {
  fn now_ms(&self) -> u64 {
    self.now.load(Ordering::SeqCst)
  }
  fn unix(&self) -> i64 {
    1_800_000_000 + (self.now_ms() / 1000) as i64 + self.days.load(Ordering::SeqCst) as i64 * 86_400
  }
  fn sleep(&self, time: Duration) {
    let now = self.now.fetch_add(time.as_millis().max(1) as u64, Ordering::SeqCst) + time.as_millis() as u64;
    let at = self.cancel_at.load(Ordering::SeqCst);
    if at > 0 && now >= at {
      self.cancel.store(true, Ordering::SeqCst);
    }
  }
}

type Answer = std::result::Result<Reply, NetError>;
type Fault = fn() -> Answer;
/// When each request was made, and for what.
type Log = Arc<Mutex<Vec<(u64, Request)>>>;

struct Fake<F> {
  answer: F,
  clock: Arc<TestClock>,
  log: Log,
}

impl<F: Fn(&Request, usize) -> Answer + Send + Sync> Transport for Fake<F> {
  fn get(&self, request: &Request) -> Answer {
    let mut log = self.log.lock().unwrap();
    let n = log.len();
    log.push((self.clock.now_ms(), request.clone()));
    (self.answer)(request, n)
  }
}

struct Bench {
  enricher: Enricher,
  clock: Arc<TestClock>,
  log: Log,
}

impl Bench {
  fn new(answer: impl Fn(&Request, usize) -> Answer + Send + Sync + 'static) -> Bench {
    Bench::with_cache(Cache::in_memory().unwrap(), answer)
  }
  fn with_cache(cache: Cache, answer: impl Fn(&Request, usize) -> Answer + Send + Sync + 'static) -> Bench {
    let (clock, log) = (Arc::new(TestClock::default()), Log::default());
    let fake = Fake {
      answer,
      clock: clock.clone(),
      log: log.clone(),
    };
    Bench {
      enricher: Enricher::with_parts(allowed(), Box::new(fake), clock.clone(), cache),
      clock,
      log,
    }
  }
  fn run(&self, songs: &[SongFacts], ask: &Ask) -> (Vec<Proposal>, RunReport) {
    let mut all = Vec::new();
    let report = self
      .enricher
      .run(songs, ask, &self.clock.cancel, &mut |p, _| all.push(p.clone()));
    (all, report)
  }
  fn one(&self, s: &SongFacts, ask: &Ask) -> Proposal {
    let (mut all, report) = self.run(std::slice::from_ref(s), ask);
    assert_eq!(report.stopped, None);
    all.remove(0)
  }
  fn requests(&self) -> usize {
    self.log.lock().unwrap().len()
  }
  fn enricher_cache(&self) -> &Cache {
    self.enricher.cache()
  }
}

fn allowed() -> Allowed {
  Allowed::from_switches(&Switches {
    online_lookups: true,
    musicbrainz: true,
    lrclib: true,
  })
  .unwrap()
}

const YEARS: Ask = Ask {
  years: true,
  albums: false,
  lyrics: false,
  genres: false,
  names: false,
  recheck_years: false,
};
const YEARS_ALBUMS: Ask = Ask { albums: true, ..YEARS };
const LYRICS: Ask = Ask {
  years: false,
  albums: false,
  lyrics: true,
  genres: false,
  names: false,
  recheck_years: false,
};

fn song(title: &str, artist: &str, duration_ms: u64) -> SongFacts {
  SongFacts {
    id: "song-1".into(),
    title: title.into(),
    artist: artist.into(),
    duration_ms,
    ..SongFacts::default()
  }
}

fn status(status: u16, body: impl Into<Vec<u8>>) -> Answer {
  Ok(Reply {
    status,
    content_type: "application/json".into(),
    retry_after: String::new(),
    body: body.into(),
  })
}

fn ok(body: impl Into<Vec<u8>>) -> Answer {
  status(200, body)
}

fn later(code: u16, retry_after: &str) -> Answer {
  Ok(Reply {
    retry_after: retry_after.into(),
    ..status(code, &include_bytes!("fixtures/mb_busy.json")[..]).unwrap()
  })
}

const BOHEMIAN: &[u8] = include_bytes!("fixtures/mb_bohemian_rhapsody.json");
const HOTEL: &[u8] = include_bytes!("fixtures/mb_hotel_california.json");
const SUKIYAKI: &[u8] = include_bytes!("fixtures/mb_sukiyaki.json");
const CRAZY: &[u8] = include_bytes!("fixtures/mb_crazy_in_love.json");
const KINO: &[u8] = include_bytes!("fixtures/mb_kino.json");
const MISSING: &[u8] = include_bytes!("fixtures/mb_missing.json");
const GROUP: &[u8] = include_bytes!("fixtures/mb_release_group.json");
const GET: &[u8] = include_bytes!("fixtures/lrclib_get.json");
const GET_NO_ALBUM: &[u8] = include_bytes!("fixtures/lrclib_get_no_album.json");
const NOT_FOUND: &[u8] = include_bytes!("fixtures/lrclib_not_found.json");
const SEARCH: &[u8] = include_bytes!("fixtures/lrclib_search.json");
const INSTRUMENTAL: &[u8] = include_bytes!("fixtures/lrclib_search_instrumental.json");
const EMPTY: &[u8] = b"{\"count\":0,\"recordings\":[]}";

fn group_of(year: i32) -> Vec<u8> {
  json!({"id": "x", "first-release-date": format!("{year}-01-01")})
    .to_string()
    .into_bytes()
}

/// Answers every recording question with `recordings` and every album question with `first`.
fn music(recordings: &[u8], first: i32) -> Bench {
  let recordings = recordings.to_vec();
  Bench::new(move |r, _| match r {
    Request::Recordings { .. } => ok(recordings.clone()),
    Request::ReleaseGroup { .. } => ok(group_of(first)),
    _ => status(404, NOT_FOUND),
  })
}

/// The year, or the reason for none.
fn year(p: &Proposal) -> std::result::Result<i32, ReasonCode> {
  match &p.year {
    Part::Found { value, .. } => Ok(value.year),
    Part::Nothing { reason } => Err(reason.code),
    other => panic!("{other:?}"),
  }
}

fn sureness(p: &Proposal) -> Confidence {
  match &p.year {
    Part::Found { confidence, .. } => *confidence,
    other => panic!("{other:?}"),
  }
}

fn album(p: &Proposal) -> std::result::Result<&str, ReasonCode> {
  match &p.album {
    Part::Found { value, .. } => Ok(value),
    Part::Nothing { reason } => Err(reason.code),
    other => panic!("{other:?}"),
  }
}

fn lyrics(p: &Proposal) -> std::result::Result<&Lyrics, ReasonCode> {
  match &p.lyrics {
    Part::Found { value, .. } => Ok(value),
    Part::Nothing { reason } => Err(reason.code),
    other => panic!("{other:?}"),
  }
}

// Hand-made recordings.

fn uuid(n: usize) -> String {
  format!("00000000-0000-4000-8000-{n:012}")
}

/// The same name is always the same artist.
fn artist_id(name: &str) -> String {
  uuid(name.bytes().map(usize::from).sum::<usize>())
}

fn credit(names: &[&str]) -> Value {
  let last = names.len() - 1;
  let one = |(i, n): (usize, &&str)| {
    let join = if i == last { "" } else { " feat. " };
    json!({"name": n, "joinphrase": join, "artist": {"id": artist_id(n), "name": n}})
  };
  names.iter().enumerate().map(one).collect()
}

/// A release: "Album", "Album+Live", "Single"; `VA` at the end for various artists.
fn rel(kind: &str, title: &str, date: &str) -> Value {
  let (kind, various) = kind.strip_suffix(" VA").map_or((kind, false), |k| (k, true));
  let (status, kind) = kind.split_once(' ').unwrap_or(("Official", kind));
  let mut types = kind.split('+');
  let primary = types.next();
  let id = uuid(title.bytes().map(usize::from).sum::<usize>() + 7_000_000 + kind.len());
  let by = if various { "Various Artists" } else { "Somebody" };
  json!({
    "id": uuid(1), "status": status, "title": title, "date": date,
    "artist-credit": [{"name": by, "artist": {"id": artist_id(by), "name": by}}],
    "release-group": {"id": id, "title": title, "primary-type": primary,
                      "secondary-types": types.collect::<Vec<_>>()},
  })
}

fn rec(title: &str, names: &[&str], length: u64, releases: &[Value]) -> Value {
  let seed = title.len() * 1000 + length as usize;
  json!({"id": uuid(seed), "title": title, "length": length, "artist-credit": credit(names), "releases": releases})
}

fn noted(mut recording: Value, comment: &str) -> Value {
  recording["disambiguation"] = comment.into();
  recording
}

fn answer(recordings: &[Value]) -> Vec<u8> {
  json!({"count": recordings.len(), "recordings": recordings})
    .to_string()
    .into_bytes()
}

#[test]
fn recorded_answers() {
  let check = |data: &[u8], first, s: SongFacts, want: std::result::Result<i32, ReasonCode>| {
    let p = music(data, first).one(&s, &YEARS_ALBUMS);
    assert_eq!(year(&p), want, "{} / {}: {:?}", s.title, s.artist, p.year);
    p
  };
  // 350 releases, karaoke, 5.1 mixes, videos, a cast album, a live one: the album of 1975.
  let p = check(
    BOHEMIAN,
    1975,
    song("Bohemian Rhapsody - Remastered 2011", "Queen", 354_500),
    Ok(1975),
  );
  assert_eq!(sureness(&p), Confidence::High);
  assert_eq!(album(&p), Ok("A Night at the Opera"));
  assert!(!p.musicbrainz.unwrap().recording.is_empty());
  check(
    BOHEMIAN,
    1975,
    song("Queen - Bohemian Rhapsody (Official Video)", "Queen Official", 355_000),
    Ok(1975),
  );
  check(
    BOHEMIAN,
    1975,
    song("Bohemian Rhapsody", "Some Tribute", 355_000),
    Err(ReasonCode::NoMatch),
  );
  check(
    BOHEMIAN,
    1975,
    song("Bohemian Rhapsody", "Queen", 375_000),
    Err(ReasonCode::NoMatch),
  );
  // The studio song among 35 recordings; its album says the same.
  check(HOTEL, 1976, song("Hotel California", "The Eagles", 391_000), Ok(1976));
  // The live one of 1994: MusicBrainz' own date for that recording is 1976, its releases are not.
  // The place, the year or the album must say so: any concert has the song in about this length.
  let live = song("Hotel California (Live)", "Eagles", 432_500);
  check(HOTEL, 1994, live.clone(), Err(ReasonCode::Ambiguous));
  let named = song("Hotel California (Live 1994)", "Eagles", 432_500);
  check(HOTEL, 1994, named, Ok(1994));
  // One with more words of its own is known only from a compilation.
  let named = song("Hotel California (Live on MTV, 1994)", "Eagles", 432_500);
  check(HOTEL, 1994, named, Err(ReasonCode::OnlyCompilations));
  let by_title_and_album = SongFacts {
    album: "Hell Freezes Over".into(),
    ..live.clone()
  };
  assert_eq!(year(&music(HOTEL, 1994).one(&by_title_and_album, &YEARS)), Ok(1994));
  // The same without the word in the title, but with a file name or an album that says it.
  let quiet = SongFacts {
    title: "Hotel California".into(),
    ..live
  };
  let by_file = SongFacts {
    file_name: "Hotel California (Live) - Eagles.m4a".into(),
    ..quiet.clone()
  };
  check(HOTEL, 1994, by_file, Err(ReasonCode::Ambiguous));
  let by_album = SongFacts {
    album: "Hell Freezes Over (Live)".into(),
    ..quiet.clone()
  };
  assert_eq!(year(&music(HOTEL, 1994).one(&by_album, &YEARS)), Ok(1994));
  // Without any such word the length fits no studio recording that is on an album of its own.
  check(HOTEL, 1976, quiet, Err(ReasonCode::OnlyCompilations));
  // Japanese: the single of 1961 is the first, but he recorded the song again and again until 1974,
  // so only the album tells. 6 seconds longer, on an album of 1963, the single speaks against it.
  let sakamoto = "\u{5742}\u{672c}\u{4e5d}";
  let title = "\u{4e0a}\u{3092}\u{5411}\u{3044}\u{3066}\u{6b69}\u{3053}\u{3046}";
  check(
    SUKIYAKI,
    1961,
    song(title, sakamoto, 185_500),
    Err(ReasonCode::Ambiguous),
  );
  let by_album = SongFacts {
    album: title.into(),
    ..song(title, sakamoto, 185_500)
  };
  assert_eq!(year(&music(SUKIYAKI, 1961).one(&by_album, &YEARS)), Ok(1961));
  let later = SongFacts {
    album: "\u{4e5d}\u{3061}\u{3083}\u{3093}\u{306e}\u{6b4c}".into(),
    ..song(title, sakamoto, 191_500)
  };
  assert_eq!(
    year(&music(SUKIYAKI, 1963).one(&later, &YEARS)),
    Err(ReasonCode::Unsure)
  );
  // The title in Latin letters is not what MusicBrainz has.
  check(
    SUKIYAKI,
    1961,
    song("Sukiyaki", sakamoto, 185_500),
    Err(ReasonCode::NotKnown),
  );
  // A guest, written four ways.
  for (t, a) in [
    ("Crazy in Love", "Beyonc\u{e9}"),
    ("Crazy In Love (feat. JAY-Z)", "Beyonce"),
    ("Crazy in Love", "Beyonc\u{e9}, JAY-Z"),
    ("Beyonc\u{e9} - Crazy in Love ft. JAY-Z (Official Video)", "BeyonceVEVO"),
  ] {
    let p = check(CRAZY, 2003, song(t, a, 236_000), Ok(2003));
    assert_eq!(album(&p), Ok("Dangerously in Love"), "{t}");
  }
  // Cyrillic, with a draft, a remix and a later mix of nearly the same length around it.
  let kino = "\u{41a}\u{438}\u{43d}\u{43e}";
  let blood = "\u{413}\u{440}\u{443}\u{43f}\u{43f}\u{430} \u{43a}\u{440}\u{43e}\u{432}\u{438}";
  check(KINO, 1988, song(blood, kino, 286_000), Ok(1988));
  check(KINO, 1988, song(blood, kino, 306_000), Err(ReasonCode::NoMatch));
  // The original, and a remix that many discs list under the bare title: never the remix's year.
  check(
    MISSING,
    1994,
    song("Missing", "Everything but the Girl", 246_000),
    Ok(1994),
  );
  check(
    MISSING,
    1994,
    song("Missing", "Everything but the Girl", 232_000),
    Err(ReasonCode::OnlyCompilations),
  );
}

#[test]
fn tricky_cases() {
  let album85 = || rel("Album", "First Album", "1985-03-01");
  let one = |r: Value| answer(&[r]);
  let studio = |len: u64| rec("Song", &["Band"], len, &[album85()]);
  type Case<'a> = (&'a str, SongFacts, Vec<u8>, std::result::Result<i32, ReasonCode>);
  let s = |title: &str| song(title, "Band", 200_000);
  let cases: Vec<Case> = vec![
    ("exact", s("Song"), one(studio(200_000)), Ok(1985)),
    ("1 second off", s("Song"), one(studio(201_000)), Ok(1985)),
    ("5 seconds off", s("Song"), one(studio(205_000)), Ok(1985)),
    (
      "6 seconds off",
      s("Song"),
      one(studio(206_000)),
      Err(ReasonCode::NoMatch),
    ),
    (
      "20 seconds off",
      s("Song"),
      one(studio(220_000)),
      Err(ReasonCode::NoMatch),
    ),
    (
      "remaster",
      s("Song (Remastered 2010)"),
      answer(&[
        studio(200_000),
        rec(
          "Song (2010 remaster)",
          &["Band"],
          200_500,
          &[rel("Album", "First Album", "2010-01-01")],
        ),
      ]),
      Ok(1985),
    ),
    (
      "long version, same recording",
      s("Song - Long Version"),
      one(studio(200_000)),
      Ok(1985),
    ),
    (
      "anniversary edition",
      s("Song (20th Anniversary Edition)"),
      one(studio(200_000)),
      Ok(1985),
    ),
    (
      "cover by another artist",
      s("Song"),
      one(rec("Song", &["Another"], 200_000, &[album85()])),
      Err(ReasonCode::NoMatch),
    ),
    (
      "cover first in the list",
      s("Song"),
      answer(&[
        rec("Song", &["Another"], 200_000, &[rel("Album", "Covers", "1960")]),
        studio(200_000),
      ]),
      Ok(1985),
    ),
    (
      "another song of the artist",
      s("Song"),
      one(rec("Song Two", &["Band"], 200_000, &[album85()])),
      Err(ReasonCode::NotKnown),
    ),
    (
      "compilation first, then the album",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Compilation", "Best Of", "2005"), album85()],
      )),
      Ok(1985),
    ),
    (
      "compilation a year older: the album's year is known to be late",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Compilation", "Sampler", "1984"), album85()],
      )),
      Err(ReasonCode::Unsure),
    ),
    (
      "compilation years older: the album's year is wrong",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Compilation VA", "Hits", "1979"), album85()],
      )),
      Err(ReasonCode::Unsure),
    ),
    (
      "only compilations",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Compilation", "Best Of", "2005")],
      )),
      Err(ReasonCode::OnlyCompilations),
    ),
    (
      "only a various artists album",
      s("Song"),
      one(rec("Song", &["Band"], 200_000, &[rel("Album VA", "Hits", "2005")])),
      Err(ReasonCode::OnlyCompilations),
    ),
    (
      "a film's album",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Soundtrack VA", "The Film", "1982"), album85()],
      )),
      Ok(1982),
    ),
    (
      "bootleg and promotion do not count",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[
          rel("Bootleg Album", "Tape", "1970"),
          rel("Promotion Single", "Song", "1984"),
          album85(),
        ],
      )),
      Ok(1985),
    ),
    (
      "a live album does not date the studio song",
      s("Song"),
      one(rec("Song", &["Band"], 200_000, &[rel("Album+Live", "Live", "1980")])),
      Err(ReasonCode::NoDate),
    ),
    (
      "a live recording is not the song",
      s("Song"),
      one(noted(studio(200_000), "live, 1984-05-05: Hall, Town")),
      Err(ReasonCode::NotKnown),
    ),
    (
      "live song, one live recording, nothing that says which",
      s("Song (Live)"),
      one(noted(
        rec(
          "Song",
          &["Band"],
          200_500,
          &[rel("Album+Live", "On Stage", "1990-01-01")],
        ),
        "live, 1989-05-05: Hall, Town",
      )),
      Err(ReasonCode::Ambiguous),
    ),
    (
      "live song that names the year of the concert",
      s("Song (Live 1989)"),
      answer(&[
        studio(200_000),
        noted(
          rec(
            "Song",
            &["Band"],
            200_500,
            &[rel("Album+Live", "On Stage", "1990-01-01")],
          ),
          "live, 1989-05-05: Hall, Town",
        ),
      ]),
      Ok(1990),
    ),
    (
      "live song, a studio recording that is also on a live album",
      s("Song (Live)"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[album85(), rel("Album+Live", "On Stage", "1990")],
      )),
      Err(ReasonCode::NotKnown),
    ),
    (
      "a studio song that is also on a live album",
      s("Song"),
      one(rec(
        "Song",
        &["Band"],
        200_000,
        &[rel("Album+Live", "On Stage", "1980"), album85()],
      )),
      Ok(1985),
    ),
    (
      "live song, two live recordings",
      s("Song (Live)"),
      answer(&[
        noted(
          rec("Song", &["Band"], 200_500, &[rel("Album+Live", "On Stage", "1990")]),
          "live, 1989: Hall",
        ),
        noted(
          rec("Song", &["Band"], 199_500, &[rel("Album+Live", "Again", "2001")]),
          "live, 2000: Park",
        ),
      ]),
      Err(ReasonCode::Ambiguous),
    ),
    (
      "live song that names the place",
      s("Song (Live at the Park)"),
      answer(&[
        noted(
          rec("Song", &["Band"], 200_500, &[rel("Album+Live", "On Stage", "1990")]),
          "live, 1989: Hall",
        ),
        noted(
          rec("Song", &["Band"], 199_500, &[rel("Album+Live", "Again", "2001")]),
          "live, 2000: Park",
        ),
      ]),
      Ok(2001),
    ),
    (
      "live, 3 seconds off",
      s("Song (Live)"),
      one(noted(
        rec("Song", &["Band"], 203_000, &[rel("Album+Live", "On Stage", "1990")]),
        "live",
      )),
      Err(ReasonCode::NoMatch),
    ),
    (
      "remix",
      s("Song (DJ Name Remix)"),
      answer(&[
        studio(200_000),
        rec(
          "Song (DJ Name remix)",
          &["Band"],
          200_000,
          &[rel("Single+Remix", "Song", "1997")],
        ),
        rec(
          "Song (Other remix)",
          &["Band"],
          200_000,
          &[rel("Single+Remix", "Song", "1993")],
        ),
      ]),
      Ok(1997),
    ),
    (
      "a remix the service does not know",
      s("Song (DJ Name Remix)"),
      one(studio(200_000)),
      Err(ReasonCode::NotKnown),
    ),
    (
      "a remix is not the song",
      s("Song"),
      one(rec(
        "Song (DJ Name remix)",
        &["Band"],
        200_000,
        &[rel("Single", "Song", "1980")],
      )),
      Err(ReasonCode::NotKnown),
    ),
    (
      "re-recorded",
      s("Song (Taylor's Version)"),
      one(studio(200_000)),
      Err(ReasonCode::NotKnown),
    ),
    (
      "two years for one song: the earliest",
      s("Song"),
      answer(&[
        rec("Song", &["Band"], 200_000, &[rel("Album", "Second Album", "1991")]),
        studio(200_500),
      ]),
      Ok(1985),
    ),
    (
      "an older recording of another length",
      s("Song"),
      answer(&[
        studio(200_000),
        rec("Song", &["Band"], 215_000, &[rel("Single", "Song", "1977")]),
      ]),
      Err(ReasonCode::Unsure),
    ),
    (
      "a guest only the answer names",
      s("Song"),
      one(rec("Song", &["Band", "Guest"], 200_000, &[album85()])),
      Ok(1985),
    ),
    (
      "the guest is not the artist",
      song("Song", "Guest", 200_000),
      one(rec("Song", &["Band", "Guest"], 200_000, &[album85()])),
      Err(ReasonCode::NoMatch),
    ),
    (
      "a title many songs have",
      s("Intro"),
      answer(&[
        rec("Intro", &["Band"], 200_000, &[album85()]),
        rec("Intro", &["Band"], 200_000, &[rel("Album", "Second Album", "1991")]),
      ]),
      Err(ReasonCode::Ambiguous),
    ),
    (
      "the same with the album known",
      SongFacts {
        album: "Second Album (Deluxe Edition)".into(),
        ..s("Intro")
      },
      answer(&[
        rec("Intro", &["Band"], 200_000, &[album85()]),
        rec("Intro", &["Band"], 200_000, &[rel("Album", "Second Album", "1991")]),
      ]),
      Ok(1991),
    ),
    (
      "no date anywhere",
      s("Song"),
      one(rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "")])),
      Err(ReasonCode::NoDate),
    ),
    (
      "a date that makes no sense",
      s("Song"),
      one(rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "0001")])),
      Err(ReasonCode::NoDate),
    ),
    (
      "no length on the recording",
      s("Song"),
      one(json!({"id": uuid(9), "title": "Song", "length": null, "artist-credit": credit(&["Band"])})),
      Err(ReasonCode::NotKnown),
    ),
    ("unknown", s("Song"), EMPTY.to_vec(), Err(ReasonCode::NotKnown)),
    (
      "no artist",
      song("Song", "", 200_000),
      EMPTY.to_vec(),
      Err(ReasonCode::NoArtist),
    ),
    (
      "various artists is nobody",
      song("Song", "Various Artists", 200_000),
      EMPTY.to_vec(),
      Err(ReasonCode::NoArtist),
    ),
    (
      "no title",
      song(" ", "Band", 200_000),
      EMPTY.to_vec(),
      Err(ReasonCode::NoTitle),
    ),
    (
      "no length",
      song("Song", "Band", 0),
      EMPTY.to_vec(),
      Err(ReasonCode::NoDuration),
    ),
  ];
  for (name, facts, data, want) in cases {
    let p = music(&data, want.unwrap_or(1985)).one(&facts, &YEARS);
    assert_eq!(year(&p), want, "{name}: {:?}", p.year);
  }
}

#[test]
fn two_artists_with_one_name() {
  let other = |year: &str| {
    let mut r = rec("Song", &["Band"], 200_000, &[rel("Album", "Other Album", year)]);
    r["artist-credit"][0]["artist"]["id"] = uuid(424_242).into();
    r
  };
  let ours = rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "1985")]);
  let data = answer(&[ours, other("1968")]);
  let s = song("Song", "Band", 200_000);
  assert_eq!(year(&music(&data, 1985).one(&s, &YEARS)), Err(ReasonCode::Ambiguous));
  let s = SongFacts {
    album: "First Album".into(),
    ..s
  };
  assert_eq!(year(&music(&data, 1985).one(&s, &YEARS)), Ok(1985));
}

#[test]
fn a_later_edition_of_an_older_album_gives_no_year() {
  let data = answer(&[rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "2011")])]);
  let s = song("Song", "Band", 200_000);
  let p = music(&data, 1976).one(&s, &YEARS);
  assert_eq!(year(&p), Err(ReasonCode::Unsure));
  // The album's own year agrees: sure. Not known: less sure.
  assert_eq!(sureness(&music(&data, 2011).one(&s, &YEARS)), Confidence::High);
  let data2 = data.clone();
  let b = Bench::new(move |r, _| match r {
    Request::ReleaseGroup { .. } => status(404, "{}"),
    _ => ok(data2.clone()),
  });
  assert_eq!(sureness(&b.one(&s, &YEARS)), Confidence::Medium);
  // Two singles from that year speak for each other: no second question.
  let singles = [rel("Single", "Song", "2011"), rel("Single", "Song / Other", "2011")];
  let both = answer(&[rec("Song", &["Band"], 200_000, &singles)]);
  let b = music(&both, 1976);
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(2011));
  assert_eq!(b.requests(), 1);
}

#[test]
fn one_album_question_per_album() {
  let b = Bench::new(|r, _| match r {
    Request::ReleaseGroup { .. } => ok(group_of(1985)),
    Request::Recordings { title, .. } => ok(answer(&[rec(
      title,
      &["Band"],
      200_000,
      &[rel("Album", "First Album", "1985")],
    )])),
    _ => unreachable!(),
  });
  let songs: Vec<SongFacts> = ["One", "Two", "Three"]
    .iter()
    .map(|t| song(t, "Band", 200_000))
    .collect();
  let (all, _) = b.run(&songs, &YEARS);
  assert!(all.iter().all(|p| year(p) == Ok(1985)));
  assert_eq!(b.requests(), 4);
}

#[test]
fn albums() {
  let s = song("Song", "Band", 200_000);
  let album_for = |releases: &[Value]| {
    let p = music(&answer(&[rec("Song", &["Band"], 200_000, releases)]), 1985).one(&s, &YEARS_ALBUMS);
    album(&p).map(String::from)
  };
  let first = rel("Album", "First Album", "1985-03-01");
  assert_eq!(
    album_for(&[rel("Single", "Song", "1985-01-01"), first.clone()]),
    Ok("First Album".into())
  );
  assert_eq!(album_for(&[rel("Single", "Song", "1985")]), Err(ReasonCode::SingleOnly));
  assert_eq!(
    album_for(&[first.clone(), rel("Album", "Elsewhere", "1985")]),
    Err(ReasonCode::Ambiguous)
  );
  assert_eq!(
    album_for(&[first.clone(), rel("Album", "Elsewhere", "1986")]),
    Ok("First Album".into())
  );
  assert_eq!(
    album_for(&[rel("Single", "Song", "1985"), rel("Album", "The Box", "2004")]),
    Err(ReasonCode::Unsure)
  );
  // The song's own album is never looked up.
  let has = SongFacts {
    album: "Mine".into(),
    ..s.clone()
  };
  let p = music(
    &answer(&[rec("Song", &["Band"], 200_000, std::slice::from_ref(&first))]),
    1985,
  )
  .one(&has, &YEARS_ALBUMS);
  assert_eq!(p.album, Part::NotAsked);
  // A title with control signs is not passed on.
  let bad = rel("Album", "Bad\u{7}Album", "1985");
  assert_eq!(
    year(&music(&answer(&[rec("Song", &["Band"], 200_000, &[bad])]), 1985).one(&s, &YEARS)),
    Err(ReasonCode::NoDate)
  );
}

#[test]
fn a_year_that_differs_is_marked() {
  let data = answer(&[rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "1985")])]);
  let with = |y| SongFacts {
    year: Some(y),
    ..song("Song", "Band", 200_000)
  };
  let recheck = Ask {
    recheck_years: true,
    ..YEARS
  };
  let b = music(&data, 1985);
  match b.one(&with(2011), &recheck).year {
    Part::Found { value, .. } => assert_eq!(
      value,
      YearFound {
        year: 1985,
        differs: true,
        had: Some(2011)
      }
    ),
    other => panic!("{other:?}"),
  }
  assert_eq!(b.one(&with(1985), &recheck).year, Part::AlreadyRight);
  // Without the option a song with a year is complete: nothing is asked, nothing is reported.
  let b = music(&data, 1985);
  let (all, report) = b.run(&[with(2011)], &YEARS);
  assert!(all.is_empty() && b.requests() == 0);
  assert_eq!((report.complete, report.progress.done), (1, 1));
}

#[test]
fn a_video_title_read_both_ways() {
  let data = answer(&[rec("Song", &["Band"], 200_000, &[rel("Album", "First Album", "1985")])]);
  let b = Bench::new(move |r, _| match r {
    Request::Recordings { artist, .. } if artist == "Band" => ok(data.clone()),
    Request::ReleaseGroup { .. } => ok(group_of(1985)),
    _ => ok(EMPTY),
  });
  let p = b.one(
    &song("Band - Song (Official Video) [HD]", "Some Uploader", 200_000),
    &YEARS,
  );
  assert_eq!(year(&p), Ok(1985));
  assert_eq!(sureness(&p), Confidence::Medium, "the artist came out of the title");
}

#[test]
fn more_than_one_page() {
  let page = |r: &Request, count: u64| {
    let Request::Recordings { offset, .. } = r else {
      return ok(group_of(1985));
    };
    let (title, year) = if *offset == 100 {
      ("Song", "1985")
    } else {
      ("Song", "1990")
    };
    let recordings: Vec<Value> = (0..100)
      .map(|_| rec(title, &["Band"], 200_000, &[rel("Album", year, year)]))
      .collect();
    ok(
      json!({"count": count, "recordings": recordings})
        .to_string()
        .into_bytes(),
    )
  };
  let s = song("Song", "Band", 200_000);
  let b = Bench::new(move |r, _| page(r, 200));
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(1985), "the older one is on page 2");
  let b = Bench::new(move |r, _| page(r, 900));
  assert_eq!(year(&b.one(&s, &YEARS)), Err(ReasonCode::Ambiguous));
  assert_eq!(b.requests(), 3);
}

#[test]
fn lyrics_by_the_direct_question() {
  let b = Bench::new(|_, _| ok(GET));
  let s = SongFacts {
    album: "A Night at the Opera".into(),
    ..song("Bohemian Rhapsody - Remastered 2011", "Queen", 354_500)
  };
  let p = b.one(&s, &LYRICS);
  assert!(matches!(lyrics(&p), Ok(Lyrics::Timed { lrc }) if lrc.starts_with("[00:00.05]")));
  assert!(matches!(
    p.lyrics,
    Part::Found {
      confidence: Confidence::High,
      source: Service::Lrclib,
      ..
    }
  ));
  assert_eq!(
    b.log.lock().unwrap()[0].1.url(),
    "https://lrclib.net/api/get?track_name=Bohemian%20Rhapsody&artist_name=Queen&album_name=A%20Night%20at%20the%20Opera&duration=355"
  );
  // The lrc is passed on byte for byte.
  let entry: Value = serde_json::from_slice(GET).unwrap();
  assert_eq!(
    lyrics(&p).unwrap(),
    &Lyrics::Timed {
      lrc: entry["syncedLyrics"].as_str().unwrap().into()
    }
  );
  // Without an album. With a guest the service does not name it is another version.
  let no_album = || {
    Bench::new(|r, _| match r {
      Request::LyricsGet { .. } => ok(GET_NO_ALBUM),
      _ => ok("[]"),
    })
  };
  let s = song("Crazy in Love", "Beyonce", 236_000);
  assert!(lyrics(&no_album().one(&s, &LYRICS)).is_ok());
  let s = song("Crazy in Love (feat. JAY-Z)", "Beyonce", 236_000);
  assert_eq!(lyrics(&no_album().one(&s, &LYRICS)), Err(ReasonCode::NoMatch));
  // The service answers with another song: checked, refused, then searched.
  for other in [
    song("Bohemian Rhapsody", "Another", 354_500),
    song("Other Song", "Queen", 354_500),
    song("Bohemian Rhapsody", "Queen", 358_000),
    song("Bohemian Rhapsody (Live)", "Queen", 354_500),
    song("Bohemian Rhapsody (Sped Up)", "Queen", 354_500),
  ] {
    let b = Bench::new(|r, _| match r {
      Request::LyricsGet { .. } => ok(GET),
      _ => ok("[]"),
    });
    assert_eq!(lyrics(&b.one(&other, &LYRICS)), Err(ReasonCode::NoMatch), "{other:?}");
  }
}

/// 404 for the direct question, then this search answer.
fn search(data: impl Into<Vec<u8>>) -> Bench {
  let data = data.into();
  Bench::new(move |r, _| match r {
    Request::LyricsSearch { .. } => ok(data.clone()),
    _ => status(404, NOT_FOUND),
  })
}

fn entry(title: &str, artist: &str, secs: f64, start: &str) -> Value {
  json!({"trackName": title, "artistName": artist, "albumName": "Album", "duration": secs, "instrumental": false,
         "plainLyrics": "one\ntwo", "syncedLyrics": format!("[{start}]one\n[00:30.00]two")})
}

#[test]
fn lyrics_by_searching() {
  let hotel = song("Hotel California", "Eagles", 391_000);
  let p = search(SEARCH).one(&hotel, &LYRICS);
  // Most answers start at 0:52, two at 0:16; a live album's entry is left out.
  assert!(matches!(lyrics(&p), Ok(Lyrics::Timed { lrc }) if lrc.starts_with("[00:52.")));
  assert!(matches!(
    p.lyrics,
    Part::Found {
      confidence: Confidence::Medium,
      ..
    }
  ));
  assert_eq!(
    lyrics(&search(SEARCH).one(&song("Hotel California", "Eagles", 394_000), &LYRICS)),
    Err(ReasonCode::NoMatch)
  );
  let onions = song("Green Onions", "Booker T. & the M.G.'s", 175_000);
  assert_eq!(
    lyrics(&search(INSTRUMENTAL).one(&onions, &LYRICS)),
    Ok(&Lyrics::Instrumental)
  );
  let p = search(INSTRUMENTAL).one(&onions, &LYRICS);
  assert!(!p.has_changes(), "instrumental is known, but nothing to write");
}

#[test]
fn lyrics_that_do_not_fit() {
  let s = song("Song", "Band", 200_000);
  let found = |entries: &[Value]| {
    let p = search(json!(entries).to_string()).one(&s, &LYRICS);
    lyrics(&p).cloned()
  };
  let good = || entry("Song", "Band", 200.0, "00:05.00");
  assert!(matches!(found(&[good()]), Ok(Lyrics::Timed { .. })));
  assert_eq!(
    found(&[entry("Song", "Band", 203.0, "00:05.00")]),
    Err(ReasonCode::NoMatch)
  );
  assert!(found(&[entry("Song", "Band", 202.0, "00:05.00")]).is_ok());
  assert_eq!(
    found(&[entry("Song", "Cover Band", 200.0, "00:05.00")]),
    Err(ReasonCode::NoMatch)
  );
  assert_eq!(
    found(&[entry("Song (Live)", "Band", 200.0, "00:05.00")]),
    Err(ReasonCode::NoMatch)
  );
  assert!(found(&[entry(
    "Song (Remastered 2009)",
    "The Band feat. Guest",
    200.0,
    "00:05.00"
  )])
  .is_ok());
  // Two answers, two timings: only the words are certain.
  assert!(matches!(
    found(&[good(), entry("Song", "Band", 200.0, "00:20.00")]),
    Ok(Lyrics::Plain { .. })
  ));
  // Broken timing: the plain words instead; broken everything: nothing.
  let mut broken = good();
  broken["syncedLyrics"] = "no times at all".into();
  assert!(matches!(found(&[broken.clone()]), Ok(Lyrics::Plain { .. })));
  broken["plainLyrics"] = "<html><body>Sign in</body></html>".into();
  assert_eq!(found(&[broken.clone()]), Err(ReasonCode::BadAnswer));
  broken["plainLyrics"] = Value::Null;
  assert_eq!(found(&[broken]), Err(ReasonCode::BadAnswer));
  let mut huge = good();
  huge["syncedLyrics"] = Value::Null;
  huge["plainLyrics"] = "la ".repeat(100_000).into();
  assert_eq!(found(&[huge]), Err(ReasonCode::BadAnswer));
  // A karaoke title needs no question.
  let b = search("[]");
  assert_eq!(
    lyrics(&b.one(&song("Song (Karaoke Version)", "Band", 200_000), &LYRICS)),
    Err(ReasonCode::Wordless)
  );
  assert_eq!(b.requests(), 0);
}

#[test]
fn requests_are_spaced_and_nothing_private_leaves() {
  let b = Bench::new(|r, _| match r.service() {
    Service::Musicbrainz => ok(EMPTY),
    Service::Lrclib => status(404, NOT_FOUND),
  });
  let songs: Vec<SongFacts> = (0..5)
    .map(|i| SongFacts {
      id: format!("SECRETID{i}"),
      file_name: format!("C:/SECRETPATH/SECRETFILE{i}.m4a"),
      year: None,
      ..song(&format!("Song {i} of Many"), "Band", 200_000)
    })
    .collect();
  let (all, report) = b.run(&songs, &Ask::missing());
  assert_eq!(all.len(), 5);
  assert_eq!(report.progress.requests, 15);
  let log = b.log.lock().unwrap();
  for (service, gap) in [(Service::Musicbrainz, 1000), (Service::Lrclib, 700)] {
    let times: Vec<u64> = log
      .iter()
      .filter(|(_, r)| r.service() == service)
      .map(|(t, _)| *t)
      .collect();
    assert!(times.windows(2).all(|w| w[1] - w[0] >= gap), "{service:?} {times:?}");
  }
  for (_, r) in log.iter() {
    let url = r.url();
    assert!(!url.contains("SECRET"), "{url}");
    assert!(url.starts_with(&format!("https://{}/", r.service().host())), "{url}");
  }
}

#[test]
fn one_request_at_a_time_for_the_whole_process() {
  struct Slow {
    inside: Arc<AtomicUsize>,
    most: Arc<AtomicUsize>,
  }
  impl Transport for Slow {
    fn get(&self, _: &Request) -> Answer {
      let now = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
      self.most.fetch_max(now, Ordering::SeqCst);
      std::thread::sleep(Duration::from_millis(5));
      self.inside.fetch_sub(1, Ordering::SeqCst);
      ok(EMPTY)
    }
  }
  assert!(
    Arc::ptr_eq(&Gate::shared(Service::Musicbrainz), &Gate::shared(Service::Musicbrainz)),
    "one queue per service"
  );
  let gate = Arc::new(Gate::new(Service::Musicbrainz));
  let slow = Arc::new(Slow {
    inside: Arc::default(),
    most: Arc::default(),
  });
  std::thread::scope(|scope| {
    for _ in 0..4 {
      let (gate, slow) = (gate.clone(), slow.clone());
      scope.spawn(move || {
        let (clock, cancel, requests) = (TestClock::default(), AtomicBool::new(false), std::cell::Cell::new(0));
        let allowed = allowed();
        let net = super::net::Net {
          allowed: &allowed,
          transport: slow.as_ref(),
          clock: &clock,
          cancel: &cancel,
          requests: &requests,
        };
        let request = Request::ReleaseGroup { id: uuid(1) };
        for _ in 0..3 {
          gate.call(&net, &request, |_| Some(())).unwrap();
        }
      });
    }
  });
  assert_eq!(slow.most.load(Ordering::SeqCst), 1);
}

#[test]
fn busy_services_are_asked_again_later() {
  let found = || {
    ok(answer(&[rec(
      "Song",
      &["Band"],
      200_000,
      &[rel("Album", "A", "1985"), rel("Single", "B", "1985")],
    )]))
  };
  let s = song("Song", "Band", 200_000);
  // As recorded: 503 with "Retry-After: 1", then an answer.
  let b = Bench::new(move |_, n| if n < 3 { later(503, "1") } else { found() });
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(1985));
  let times: Vec<u64> = b.log.lock().unwrap().iter().map(|l| l.0).collect();
  assert!(
    times[1] - times[0] >= 1500 && times[2] - times[1] >= 3000 && times[3] - times[2] >= 6000,
    "{times:?}"
  );
  // A longer wish is followed to the second.
  let b = Bench::new(move |_, n| if n < 1 { later(429, "30") } else { found() });
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(1985));
  assert!(b.log.lock().unwrap()[1].0 >= 30_000);
  // Too long to wait: the service is out, at once and for as long as it asked.
  let b = Bench::new(|_, _| later(429, "600"));
  let songs = [s.clone(), song("Second", "Band", 200_000)];
  let (all, report) = b.run(&songs, &YEARS);
  assert_eq!((b.requests(), all.len()), (1, 1));
  assert_eq!(year(&all[0]), Err(ReasonCode::ServiceBusy));
  assert_eq!(report.stopped.unwrap().code, StopCode::ServicesOut);
  assert_eq!(report.not_reached, 1);
  let (all, _) = b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 1, "a new run does not ask either");
  assert!(matches!(&all[0].year, Part::Nothing { reason } if reason.text.ends_with("Try again in 10 minutes.")));
  b.clock.now.fetch_add(601_000, Ordering::SeqCst);
  b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 2, "after the wait it does");
}

#[test]
fn a_service_that_keeps_failing_is_left_alone() {
  let songs: Vec<SongFacts> = (0..2400)
    .map(|i| song(&format!("Song {i} of Many"), "Band", 200_000))
    .collect();
  let faults: [(&str, Fault, usize); 8] = [
    ("503", || later(503, ""), 15),
    ("429", || later(429, ""), 9),
    ("500", || status(500, "x"), 6),
    ("timeouts", || Err(NetError::Timeout), 6),
    ("broken off", || Err(NetError::Broken), 6),
    ("huge", || Err(NetError::TooBig), 3),
    ("cut short", || ok("{\"count\":1,\"recordings\":[{\"id\":"), 6),
    ("400", || status(400, "{\"error\":\"x\"}"), 3),
  ];
  for (name, fault, requests) in faults {
    let b = Bench::new(move |_, _| fault());
    let (all, report) = b.run(&songs, &YEARS);
    assert_eq!(b.requests(), requests, "{name}");
    assert_eq!(report.stopped.unwrap().code, StopCode::ServicesOut, "{name}");
    assert_eq!((all.len(), report.notes.len()), (3, 1), "{name}");
    assert_eq!(report.not_reached, 2397, "{name}");
  }
  // A refusal is not argued with.
  let b = Bench::new(|_, _| status(403, "{}"));
  let (_, report) = b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 1);
  assert!(report.notes[0].contains("refused"), "{:?}", report.notes);
}

#[test]
fn one_service_out_leaves_the_other_working() {
  let songs: Vec<SongFacts> = (0..20)
    .map(|i| song(&format!("Song {i} of Many"), "Band", 200_000))
    .collect();
  let b = Bench::new(|r, _| match r.service() {
    Service::Musicbrainz => status(403, "{}"),
    Service::Lrclib => status(404, NOT_FOUND),
  });
  let (all, report) = b.run(&songs, &Ask::missing());
  assert_eq!((all.len(), report.stopped), (20, None));
  assert_eq!(b.requests(), 1 + 2 * 20);
  assert!(all.iter().all(|p| lyrics(p) == Err(ReasonCode::NotKnown)));
}

#[test]
fn a_dead_network_ends_the_run_with_one_reason() {
  let songs: Vec<SongFacts> = (0..2400)
    .map(|i| song(&format!("Song {i} of Many"), "Band", 200_000))
    .collect();
  let page = || {
    Ok(Reply {
      status: 200,
      content_type: "text/html; charset=utf-8".into(),
      retry_after: String::new(),
      body: b"<!doctype html><title>Sign in</title>".to_vec(),
    })
  };
  let unlabelled = || ok("\n <html>Sign in</html>");
  let faults: [(&str, Fault, StopCode, usize); 6] = [
    ("offline", || Err(NetError::Offline), StopCode::Offline, 2),
    ("no secure line", || Err(NetError::NotSecure), StopCode::NotSecure, 1),
    ("a page", page, StopCode::SignInPage, 1),
    ("a page without a label", unlabelled, StopCode::SignInPage, 1),
    ("a redirect", || status(302, ""), StopCode::SignInPage, 1),
    ("sign-in required", || status(511, ""), StopCode::SignInPage, 1),
  ];
  for (name, fault, code, requests) in faults {
    let b = Bench::new(move |_, _| fault());
    let (all, report) = b.run(&songs, &Ask::missing());
    let stop = report.stopped.unwrap();
    assert_eq!((stop.code, b.requests(), all.len()), (code, requests, 0), "{name}");
    assert!(!stop.text.is_empty() && report.notes.is_empty(), "{name}");
    assert_eq!(report.not_reached, 2400, "{name}");
    assert_eq!(
      b.enricher.one(&songs[0], &YEARS, &b.clock.cancel).map_err(|s| s.code),
      Err(code)
    );
  }
  // A phone between two networks: one more try is enough.
  let b = Bench::new(|_, n| if n == 0 { Err(NetError::Offline) } else { ok(EMPTY) });
  let (all, report) = b.run(&songs[..1], &YEARS);
  assert_eq!((all.len(), report.stopped), (1, None));
}

#[test]
fn hostile_answers_never_panic() {
  let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
  let hostile: Vec<Vec<u8>> = vec![
    b"".to_vec(),
    b"null".to_vec(),
    b"[]".to_vec(),
    b"{}".to_vec(),
    b"{\"recordings\":{}}".to_vec(),
    b"{\"count\":-1,\"recordings\":[]}".to_vec(),
    b"{\"count\":99999999999999999999999,\"recordings\":[]}".to_vec(),
    b"{\"recordings\":[null]}".to_vec(),
    b"{\"recordings\":[{\"id\":1,\"title\":2}]}".to_vec(),
    b"\xff\xfe\x00\x01".to_vec(),
    deep.into_bytes(),
    json!({"count": 5, "recordings": [{"id": "x", "title": "Song", "length": 1e300, "artist-credit": []}]})
      .to_string()
      .into_bytes(),
    answer(&[rec(
      "Song",
      &["Band"],
      200_000,
      &[
        rel("Album", "A", "1985-\u{661}\u{663}"),
        rel("Album", "B", "1985-\u{1f3b5}"),
      ],
    )]),
  ];
  for body in hostile {
    let shown = String::from_utf8_lossy(&body[..body.len().min(60)]).to_string();
    let copy = body.clone();
    let b = Bench::new(move |_, _| ok(copy.clone()));
    let s = song("Song", "Band", 200_000);
    let (all, _) = b.run(std::slice::from_ref(&s), &Ask { lyrics: true, ..YEARS });
    assert_eq!(all.len(), 1, "{shown}");
    assert!(lyrics(&all[0]).is_err(), "{shown}");
  }
}

#[test]
fn a_bad_answer_is_not_remembered() {
  let b = Bench::new(|_, n| if n < 2 { ok("nonsense") } else { ok(EMPTY) });
  let s = song("Song", "Band", 200_000);
  assert_eq!(year(&b.one(&s, &YEARS)), Err(ReasonCode::BadAnswer));
  assert_eq!(
    year(&b.one(&s, &YEARS)),
    Err(ReasonCode::NotKnown),
    "asked again at once"
  );
  // A proxy's "not found" page is no answer either.
  let b = Bench::new(|_, _| {
    Ok(Reply {
      content_type: "text/html".into(),
      ..status(404, "<html>").unwrap()
    })
  });
  assert_eq!(lyrics(&b.one(&s, &LYRICS)), Err(ReasonCode::BadAnswer));
}

#[test]
fn a_second_run_asks_only_for_what_is_new() {
  let tmp = tempfile::tempdir().unwrap();
  let (dir, root) = (tmp.path().join("data"), tmp.path().join("music"));
  let bench = || {
    Bench::with_cache(Cache::open(&dir, &root).unwrap(), |r, _| match r {
      Request::Recordings { title, .. } if title.starts_with("Known") => ok(answer(&[rec(
        title,
        &["Band"],
        200_000,
        &[rel("Album", "A", "1985"), rel("Single", "B", "1985")],
      )])),
      Request::Recordings { .. } => ok(EMPTY),
      _ => status(404, NOT_FOUND),
    })
  };
  let mut songs = vec![song("Known Song", "Band", 200_000), song("Lost Song", "Band", 200_000)];
  let b = bench();
  let (first, _) = b.run(&songs, &Ask::missing());
  assert_eq!(b.requests(), 8);
  drop(b);
  songs.push(song("Known Newcomer", "Band", 200_000));
  let b = bench();
  let (second, report) = b.run(&songs, &Ask::missing());
  assert_eq!(second[..2], first[..]);
  assert_eq!((b.requests(), report.from_cache), (3, 2));
  // Another length is another song.
  b.run(&[song("Known Song", "Band", 260_000)], &YEARS);
  assert_eq!(b.requests(), 4);
  // "Not found" is asked again after 30 days, an answer is not.
  b.clock.days.store(31, Ordering::SeqCst);
  b.run(&songs[..2], &YEARS);
  assert_eq!(b.requests(), 5);
}

/// What a run found is there again without a request and without a permission, for exactly the same facts.
#[test]
fn what_is_known_is_read_without_asking_anyone() {
  let tmp = tempfile::tempdir().unwrap();
  let (dir, root) = (tmp.path().join("data"), tmp.path().join("music"));
  let b = Bench::with_cache(Cache::open(&dir, &root).unwrap(), |r, _| match r {
    Request::Recordings { title, .. } if title.starts_with("Known") => ok(answer(&[rec(
      title,
      &["Band"],
      200_000,
      &[rel("Album", "A", "1985"), rel("Single", "B", "1985")],
    )])),
    Request::Recordings { .. } => ok(EMPTY),
    Request::LyricsGet { title, .. } if title.starts_with("Known") => {
      ok(entry(title, "Band", 200.0, "00:10.00").to_string())
    }
    _ => status(404, NOT_FOUND),
  });
  let songs = [song("Known Song", "Band", 200_000), song("Lost Song", "Band", 200_000)];
  let (found, _) = b.run(&songs, &Ask::missing());
  let asked = b.requests();
  let now = b.clock.unix();
  let cache = Cache::open(&dir, &root).unwrap();
  let known = |s: &SongFacts, ask: &Ask, now: i64| cache.known_at(s, ask, now);
  assert_eq!(known(&songs[0], &Ask::missing(), now), found[0]);
  assert_eq!(known(&songs[1], &Ask::missing(), now), found[1]);
  assert!(found[0].has_changes() && matches!(found[0].lyrics, Part::Found { .. }));
  // Only what was asked for, and nothing the song has.
  assert_eq!(known(&songs[0], &YEARS, now).lyrics, Part::NotAsked);
  let has_it = SongFacts {
    year: Some(1985),
    has_lyrics: true,
    album: "A".into(),
    ..songs[0].clone()
  };
  assert!(!known(&has_it, &Ask::missing(), now).has_changes());
  // Another song, another length, too long ago, a song nobody could ask about: nothing is known.
  let longer = SongFacts {
    duration_ms: 260_000,
    ..songs[0].clone()
  };
  for (s, at) in [
    (&song("New Song", "Band", 200_000), now),
    (&longer, now),
    (&songs[0], now + (FOUND_DAYS + 1) * 86_400),
    (&SongFacts::default(), now),
  ] {
    let p = known(s, &Ask::missing(), at);
    assert_eq!(
      (p.year, p.album, p.lyrics),
      (Part::NotAsked, Part::NotAsked, Part::NotAsked)
    );
  }
  assert_eq!(b.requests(), asked);
}

/// "None" is believed for 30 days, unless the lyrics are forgotten: a lookup the user asks for by hand asks again.
/// Only the lyrics are forgotten.
#[test]
fn forgotten_lyrics_are_asked_for_again() {
  let b = Bench::new(|r, _| match r {
    Request::Recordings { title, .. } => ok(answer(&[rec(
      title,
      &["Band"],
      200_000,
      &[rel("Album", "A", "1985"), rel("Single", "B", "1985")],
    )])),
    Request::LyricsSearch { .. } => ok("[]"),
    _ => status(404, NOT_FOUND),
  });
  let s = song("Lost Song", "Band", 200_000);
  let both = Ask { lyrics: true, ..YEARS };
  let first = b.one(&s, &both);
  assert_eq!(lyrics(&first), Err(ReasonCode::NotKnown));
  assert!(year(&first).is_ok());
  let asked = b.requests();
  assert_eq!(lyrics(&b.one(&s, &both)), Err(ReasonCode::NotKnown));
  assert_eq!(b.requests(), asked, "all of it from the cache");
  b.enricher_cache().forget_lyrics(&s);
  let now = b.clock.unix();
  assert_eq!(b.enricher_cache().known_at(&s, &LYRICS, now).lyrics, Part::NotAsked);
  assert_eq!(b.enricher_cache().known_at(&s, &YEARS, now).year, first.year);
  assert_eq!(lyrics(&b.one(&s, &both)), Err(ReasonCode::NotKnown));
  let lyric_questions = b.log.lock().unwrap()[asked..]
    .iter()
    .filter(|(_, r)| matches!(r, Request::LyricsGet { .. } | Request::LyricsSearch { .. }))
    .count();
  assert_eq!(b.requests() - asked, lyric_questions, "the year is not asked for again");
  assert!(lyric_questions > 0);
}

#[test]
fn cancel_takes_effect_between_requests_and_in_waits() {
  let songs: Vec<SongFacts> = (0..50)
    .map(|i| song(&format!("Song {i} of Many"), "Band", 200_000))
    .collect();
  let b = Bench::new(|_, _| ok(EMPTY));
  b.clock.cancel_at.store(2_500, Ordering::SeqCst);
  let (all, report) = b.run(&songs, &YEARS);
  assert_eq!(report.stopped.unwrap().code, StopCode::Cancelled);
  assert_eq!((b.requests(), all.len(), report.not_reached), (3, 3, 47));
  assert!(b.clock.now_ms() < 2_700, "within a tenth of a second");
  // Going on is cheap: what was found is not asked for again.
  b.clock.cancel.store(false, Ordering::SeqCst);
  b.clock.cancel_at.store(0, Ordering::SeqCst);
  b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 50);
  // Also during a long wait for a busy service.
  let b = Bench::new(|_, _| later(503, "60"));
  b.clock.cancel_at.store(5_000, Ordering::SeqCst);
  let (_, report) = b.run(&songs, &YEARS);
  assert_eq!(report.stopped.unwrap().code, StopCode::Cancelled);
  assert!(b.clock.now_ms() < 5_200 && b.requests() == 1);
}

#[test]
fn nothing_is_asked_while_the_switches_are_off() {
  let on = Switches {
    online_lookups: true,
    musicbrainz: true,
    lrclib: true,
  };
  for off in [
    Switches::default(),
    Switches {
      online_lookups: false,
      ..on
    },
    Switches {
      musicbrainz: false,
      lrclib: false,
      ..on
    },
  ] {
    assert!(matches!(Allowed::from_switches(&off), Err(Error::Refused(_))));
  }
  let b = {
    let (clock, log) = (Arc::new(TestClock::default()), Log::default());
    let fake = Fake {
      answer: |_: &Request, _| status(404, NOT_FOUND),
      clock: clock.clone(),
      log: log.clone(),
    };
    let allowed = Allowed::from_switches(&Switches {
      musicbrainz: false,
      ..on
    })
    .unwrap();
    Bench {
      enricher: Enricher::with_parts(allowed, Box::new(fake), clock.clone(), Cache::in_memory().unwrap()),
      clock,
      log,
    }
  };
  let s = song("Song", "Band", 200_000);
  let p = b.one(&s, &Ask::missing());
  assert_eq!(year(&p), Err(ReasonCode::ServiceOff));
  assert_eq!(lyrics(&p), Err(ReasonCode::NotKnown));
  let services: BTreeSet<&str> = b.log.lock().unwrap().iter().map(|l| l.1.service().host()).collect();
  assert_eq!(services.into_iter().collect::<Vec<_>>(), ["lrclib.net"]);
  // Songs that need only the service that is off are counted, not reported one by one.
  let (all, report) = b.run(&vec![s; 100], &YEARS);
  assert_eq!((all.len(), report.service_off, report.stopped), (0, 100, None));
}

#[test]
fn an_enricher_can_move_to_a_worker_thread() {
  fn movable<T: Send>() {}
  movable::<Enricher>();
}

#[test]
fn proposals_travel_as_json() {
  let b = Bench::new(|r, _| match r {
    Request::Recordings { .. } => ok(BOHEMIAN),
    Request::ReleaseGroup { .. } => ok(GROUP),
    Request::Artist { id } => ok(json!({"id": id, "genres": [{"name": "rock", "count": 5}]}).to_string()),
    Request::LyricsGet { .. } => ok(GET),
    _ => unreachable!(),
  });
  let p = b.one(&song("Bohemian Rhapsody", "Queen", 354_500), &Ask::missing());
  assert!(p.has_changes());
  let wire = serde_json::to_string(&p).unwrap();
  assert_eq!(serde_json::from_str::<Proposal>(&wire).unwrap(), p);
  let v: Value = serde_json::from_str(&wire).unwrap();
  assert_eq!(v["year"]["state"], "found");
  assert_eq!(v["year"]["value"]["year"], 1975);
  assert_eq!(v["lyrics"]["value"]["kind"], "timed");
  assert_eq!(v["lyrics"]["source"], "lrclib");
}
