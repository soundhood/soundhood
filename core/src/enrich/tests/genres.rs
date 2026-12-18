//! Genres in whole runs: which votes count, what is asked and how often, what is kept. The votes are made up.

use super::super::cache::key;
use super::super::run::answer_key;
use super::*;

const GENRES: Ask = Ask {
  years: false,
  albums: false,
  lyrics: false,
  genres: true,
  names: false,
  recheck_years: false,
};

/// Votes as MusicBrainz lists them: "rock 5, hard rock 2".
fn votes(text: &str) -> Value {
  let parts = text.split(", ").filter(|p| !p.is_empty());
  let one = |p: &str| {
    let (name, n) = p.rsplit_once(' ').unwrap();
    json!({"name": name, "count": n.parse::<i64>().unwrap()})
  };
  parts.map(one).collect()
}

fn tagged(mut recording: Value, text: &str) -> Value {
  recording["tags"] = votes(text);
  recording
}

fn with_id(mut recording: Value, n: usize) -> Value {
  recording["id"] = uuid(n).into();
  recording
}

/// An album of 1985 by `by`, with its votes and theirs.
fn group(text: &str, by: &[(&str, &str)]) -> Vec<u8> {
  let credit = |(name, voted): &(&str, &str)| {
    json!({"name": name, "joinphrase": "",
      "artist": {"id": artist_id(name), "name": name, "genres": votes(voted)}})
  };
  let credits: Vec<Value> = by.iter().map(credit).collect();
  json!({"id": uuid(9), "first-release-date": "1985-01-01", "secondary-types": [], "genres": votes(text),
    "artist-credit": credits})
  .to_string()
  .into_bytes()
}

fn artist(name: &str, text: &str) -> Vec<u8> {
  json!({"id": artist_id(name), "name": name, "genres": votes(text)})
    .to_string()
    .into_bytes()
}

/// The genre and how sure, or the reason for none.
fn genre(p: &Proposal) -> std::result::Result<(&str, Confidence), ReasonCode> {
  match &p.genre {
    Part::Found { value, confidence, .. } => Ok((value, *confidence)),
    Part::Nothing { reason } => Err(reason.code),
    other => panic!("{other:?}"),
  }
}

const ROCK: std::result::Result<(&str, Confidence), ReasonCode> = Ok(("Rock", Confidence::High));

/// Every recording question gets `recordings`, every album `album`, every artist `by`.
fn bench(recordings: Vec<u8>, album: Vec<u8>, by: Vec<u8>) -> Bench {
  Bench::new(move |r, _| match r {
    Request::Recordings { .. } => ok(recordings.clone()),
    Request::ReleaseGroup { .. } => ok(album.clone()),
    Request::Artist { .. } => ok(by.clone()),
    _ => status(404, NOT_FOUND),
  })
}

fn first_album() -> Value {
  rel("Album", "First Album", "1985-03-01")
}

fn the_song() -> SongFacts {
  song("Song", "Band", 200_000)
}

fn asked(b: &Bench) -> (usize, usize, usize) {
  let log = b.log.lock().unwrap();
  let count = |f: fn(&Request) -> bool| log.iter().filter(|(_, r)| f(r)).count();
  (
    count(|r| matches!(r, Request::Recordings { .. })),
    count(|r| matches!(r, Request::ReleaseGroup { .. })),
    count(|r| matches!(r, Request::Artist { .. })),
  )
}

#[test]
fn every_recording_that_is_the_song_is_counted_and_no_other() {
  let of = |n: usize, len: u64, text: &str| with_id(tagged(rec("Song", &["Band"], len, &[first_album()]), text), n);
  // Two that are the song, with two votes each: only together enough.
  let ours = [of(1, 200_000, "hard rock 2"), of(2, 203_000, "classic rock 2, party 8")];
  let others = [
    // Another length, another artist, a live one, a video, a guest nobody named.
    of(3, 225_000, "techno 50"),
    with_id(
      tagged(rec("Song", &["Other Band"], 200_000, &[first_album()]), "techno 50"),
      4,
    ),
    with_id(
      tagged(rec("Song (Live)", &["Band"], 200_000, &[first_album()]), "techno 50"),
      5,
    ),
    {
      let mut video = of(6, 200_000, "techno 50");
      video["video"] = true.into();
      video
    },
    with_id(
      tagged(rec("Song", &["Band", "Guest"], 200_000, &[first_album()]), "techno 50"),
      7,
    ),
    noted(of(8, 200_000, "techno 50"), "some odd take"),
  ];
  let all: Vec<Value> = ours.iter().chain(&others).cloned().collect();
  let b = bench(answer(&all), group("", &[("Band", "rock 6")]), Vec::new());
  let p = b.one(&the_song(), &GENRES);
  assert_eq!(genre(&p), ROCK, "{:?}", p.genre);
  let Part::Found { why, source, .. } = &p.genre else {
    unreachable!()
  };
  assert_eq!(
    why,
    "4 of 4 votes on MusicBrainz (classic rock, hard rock), and its artist is Rock too."
  );
  assert_eq!(*source, Service::Musicbrainz);
  assert!(p.has_changes());
  assert_eq!(
    (p.year, p.album, p.lyrics),
    (Part::NotAsked, Part::NotAsked, Part::NotAsked)
  );
}

#[test]
fn the_song_album_and_artist_each_count_and_each_is_asked_for_once() {
  let b = Bench::new(|r, _| match r {
    Request::Recordings { title, .. } => ok(answer(&[rec(title, &["Band"], 200_000, &[first_album()])])),
    Request::ReleaseGroup { .. } => ok(group("hard rock 5", &[("Band", "rock 6")])),
    _ => unreachable!("the artist came with the album"),
  });
  let songs: Vec<SongFacts> = ["One", "Two", "Three"]
    .iter()
    .map(|t| song(t, "Band", 200_000))
    .collect();
  let (all, report) = b.run(&songs, &GENRES);
  assert!(all.iter().all(|p| genre(p) == ROCK));
  assert_eq!((asked(&b), report.progress.genres), ((3, 1, 0), 3));
  // Years and albums come with the same search.
  let everything = Ask {
    years: true,
    albums: true,
    ..GENRES
  };
  let b = Bench::new(|r, _| match r {
    Request::Recordings { title, .. } => ok(answer(&[rec(title, &["Band"], 200_000, &[first_album()])])),
    Request::ReleaseGroup { .. } => ok(group("hard rock 5", &[("Band", "rock 6")])),
    _ => unreachable!(),
  });
  let (all, _) = b.run(&songs, &everything);
  assert!(all
    .iter()
    .all(|p| genre(p) == ROCK && year(p) == Ok(1985) && album(p) == Ok("First Album")));
  assert_eq!(asked(&b), (3, 1, 0));
}

#[test]
fn the_songs_own_album_is_asked_about_else_the_first() {
  let group_of = |title: &str| {
    let r = rel("Album", title, "1985");
    r["release-group"]["id"].as_str().unwrap().to_string()
  };
  let releases = [
    rel("Single", "Song", "1984-01-01"),
    rel("Album", "Later", "1990"),
    first_album(),
    rel("Album+Compilation", "Hits", "1983"),
  ];
  let data = answer(&[rec("Song", &["Band"], 200_000, &releases)]);
  for (album, want) in [
    ("", group_of("First Album")),
    ("Later", group_of("Later")),
    ("Hits", group_of("First Album")),
    ("Not There", group_of("First Album")),
  ] {
    let b = bench(data.clone(), group("hard rock 5", &[("Band", "rock 6")]), Vec::new());
    let s = SongFacts {
      album: album.into(),
      ..the_song()
    };
    assert_eq!(genre(&b.one(&s, &GENRES)), ROCK, "{album}");
    let log = b.log.lock().unwrap();
    let ids: Vec<&Request> = log.iter().map(|(_, r)| r).skip(1).collect();
    assert_eq!(ids, [&Request::ReleaseGroup { id: want }], "{album}");
  }
}

#[test]
fn an_artist_the_album_is_not_by_is_asked_about_once() {
  let b = Bench::new(|r, _| match r {
    Request::Recordings { title, .. } => ok(answer(&[rec(
      title,
      &["Band"],
      200_000,
      &[rel("Album+Soundtrack VA", "The Film", "1985")],
    )])),
    Request::ReleaseGroup { .. } => unreachable!("not the artist's"),
    Request::Artist { id } if *id == artist_id("Band") => ok(artist("Band", "rock 6")),
    _ => unreachable!(),
  });
  let songs = [song("One", "Band", 200_000), song("Two", "Band", 200_000)];
  let (all, _) = b.run(&songs, &GENRES);
  assert!(all.iter().all(|p| genre(p) == Ok(("Rock", Confidence::Medium))));
  assert_eq!(asked(&b), (2, 0, 1));
  // An album that turns out to be somebody else's: its votes do not count.
  let data = answer(&[rec("Song", &["Band"], 200_000, &[first_album()])]);
  let b = bench(
    data,
    group("techno 50", &[("Other", "techno 9")]),
    artist("Band", "rock 6"),
  );
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), Ok(("Rock", Confidence::Medium)));
  assert_eq!(asked(&b), (1, 1, 1));
  // On compilations only: no album to ask about, and the artist alone is never certain.
  let hits = [rel("Album+Compilation", "Hits", "1985")];
  let data = answer(&[rec("Song", &["Band"], 200_000, &hits)]);
  let b = bench(data, Vec::new(), artist("Band", "rock 6"));
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), Ok(("Rock", Confidence::Medium)));
  assert_eq!(asked(&b), (1, 0, 1));
}

/// A remix says nothing of the album it is on: nothing more is asked.
#[test]
fn a_remix_rests_on_its_own_votes() {
  let title = "Song (Someone Remix)";
  let remix = |text: &str| {
    tagged(
      rec(title, &["Band"], 200_000, &[rel("Album+Remix", "Mixes", "1990")]),
      text,
    )
  };
  for (text, want) in [
    ("techno 5", Ok(("House & Techno", Confidence::Medium))),
    ("techno 2", Err(ReasonCode::Unsure)),
    ("", Err(ReasonCode::NoGenre)),
  ] {
    let b = bench(answer(&[remix(text)]), group("pop 9", &[("Band", "pop 9")]), Vec::new());
    assert_eq!(genre(&b.one(&song(title, "Band", 200_000), &GENRES)), want, "{text}");
    assert_eq!(asked(&b), (1, 0, 0));
  }
}

/// No certain match, no genre: the same refusals as for the year, and no request after the search.
#[test]
fn a_song_that_is_not_certainly_found_gets_none() {
  let song_of = |names: &[&str], len: u64| tagged(rec("Song", names, len, &[first_album()]), "rock 9");
  let mut namesake = with_id(song_of(&["Band"], 200_000), 77);
  namesake["artist-credit"][0]["artist"]["id"] = uuid(424_242).into();
  for (name, list, want) in [
    ("nothing", vec![], ReasonCode::NotKnown),
    (
      "another artist",
      vec![song_of(&["Someone"], 200_000)],
      ReasonCode::NoMatch,
    ),
    ("another length", vec![song_of(&["Band"], 215_000)], ReasonCode::NoMatch),
    (
      "two artists of one name",
      vec![song_of(&["Band"], 200_000), namesake],
      ReasonCode::Ambiguous,
    ),
  ] {
    let b = bench(answer(&list), group("rock 9", &[("Band", "rock 9")]), Vec::new());
    assert_eq!(genre(&b.one(&the_song(), &GENRES)), Err(want), "{name}");
    assert_eq!(asked(&b), (1, 0, 0), "{name}");
  }
  for s in [song("", "Band", 1), song("Song", "", 1), song("Song", "Band", 0)] {
    let b = bench(Vec::new(), Vec::new(), Vec::new());
    assert!(genre(&b.one(&s, &GENRES)).is_err());
    assert_eq!(b.requests(), 0);
  }
  // A composer's year could be anyone's; what the music is, is said all the same, but not for certain.
  let composer = {
    let mut r = song_of(&["Band"], 200_000);
    r["artist-credit"][0]["artist"]["disambiguation"] = "composer".into();
    r
  };
  let b = bench(answer(&[composer]), group("", &[("Band", "rock 9")]), Vec::new());
  let p = b.one(&the_song(), &Ask { years: true, ..GENRES });
  assert_eq!(
    (year(&p), genre(&p)),
    (Err(ReasonCode::Ambiguous), Ok(("Rock", Confidence::Medium)))
  );
  // A year that cannot be told does not stop the genre.
  let apart = [
    tagged(
      rec("Song", &["Band"], 200_000, &[rel("Album", "Old", "1970")]),
      "rock 3",
    ),
    with_id(
      tagged(
        rec("Song", &["Band"], 200_000, &[rel("Album", "New", "1999")]),
        "rock 3",
      ),
      3,
    ),
  ];
  let b = bench(answer(&apart), group("", &[("Band", "rock 9")]), Vec::new());
  let both = Ask { years: true, ..GENRES };
  let p = b.one(&the_song(), &both);
  assert_eq!((year(&p), genre(&p)), (Err(ReasonCode::Ambiguous), ROCK));
}

#[test]
fn a_song_that_has_a_genre_is_not_asked_about() {
  let b = bench(Vec::new(), Vec::new(), Vec::new());
  let has = SongFacts {
    has_genre: true,
    ..the_song()
  };
  let (all, report) = b.run(&[has], &GENRES);
  assert_eq!((all.len(), report.complete, b.requests()), (0, 1, 0));
  // Off in Settings: only what the other service has.
  let allowed = Allowed::from_switches(&Switches {
    online_lookups: true,
    musicbrainz: false,
    lrclib: true,
  });
  let e = Enricher::with_parts(
    allowed.unwrap(),
    Box::new(Fake {
      answer: |_: &Request, _| panic!("nothing may be asked"),
      clock: b.clock.clone(),
      log: b.log.clone(),
    }),
    b.clock.clone(),
    Cache::in_memory().unwrap(),
  );
  let report = e.run(&[the_song()], &GENRES, &AtomicBool::new(false), &mut |_, _| {
    panic!("nothing is found")
  });
  assert_eq!((report.service_off, b.requests()), (1, 0));
}

/// What was looked up before there were genres is kept: only a wanted genre is asked for, and it changes nothing else.
#[test]
fn answers_from_before_there_were_genres_are_kept() {
  let cache = Cache::in_memory().unwrap();
  let s = the_song();
  let b = bench(
    answer(&[rec("Song", &["Band"], 200_000, &[first_album()])]),
    group("hard rock 5", &[("Band", "rock 6")]),
    Vec::new(),
  );
  // The rows an earlier version wrote: the year and the album's own year, no search and no votes.
  let before = json!({"Ok": {"year": 1985, "confidence": "high", "why": "Kept.", "album": {"Ok": "First Album"},
    "ids": {"recording": "", "artists": [], "release": "", "release_group": ""}, "check_groups": []}});
  let now = b.clock.unix();
  cache.put(&answer_key(&s, "year"), true, &before, now);
  let id = first_album()["release-group"]["id"].as_str().unwrap().to_string();
  cache.put(&key(&["group", &id]), true, &Some(1985), now);
  let b = Bench {
    enricher: Enricher::with_parts(
      allowed(),
      Box::new(Fake {
        answer: |r: &Request, _| match r {
          Request::Recordings { .. } => ok(answer(&[rec("Song", &["Band"], 200_000, &[first_album()])])),
          _ => ok(group("hard rock 5", &[("Band", "rock 6")])),
        },
        clock: b.clock.clone(),
        log: b.log.clone(),
      }),
      b.clock.clone(),
      cache,
    ),
    ..b
  };
  let kept = |p: &Proposal| matches!(&p.year, Part::Found { why, .. } if why == "Kept.");
  let p = b.one(&s, &YEARS_ALBUMS);
  assert!(kept(&p), "{:?}", p.year);
  assert_eq!(b.requests(), 0, "a year and an album are not paid for again");
  assert_eq!(
    b.enricher_cache().kept_at(&s, now),
    Kept {
      search: false,
      year: true,
      genre: false,
      lyrics: false,
      names: true,
      names_right: false,
      album: s.id.clone()
    }
  );
  let all = Ask {
    genres: true,
    ..YEARS_ALBUMS
  };
  let p = b.one(&s, &all);
  assert!(kept(&p));
  assert_eq!((genre(&p), asked(&b)), (ROCK, (1, 1, 0)));
  // Now everything is known.
  let p = b.one(&s, &all);
  assert!(kept(&p));
  assert_eq!((genre(&p), b.requests()), (ROCK, 2));
  // Another song of the album: its year rests on the album's year as it was kept.
  b.one(&song("Other", "Band", 200_000), &YEARS);
  assert_eq!(asked(&b), (1 + 1, 1, 0));
}

#[test]
fn a_search_made_for_the_year_serves_the_genre_later() {
  let data = answer(&[tagged(rec("Song", &["Band"], 200_000, &[first_album()]), "hard rock 4")]);
  let b = bench(data, group("", &[("Band", "rock 6")]), Vec::new());
  assert_eq!(year(&b.one(&the_song(), &YEARS)), Ok(1985));
  assert_eq!(asked(&b), (1, 1, 0));
  let known = b.enricher_cache().known_at(&the_song(), &GENRES, b.clock.unix());
  assert_eq!(genre(&known), ROCK, "already known");
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), ROCK);
  assert_eq!(b.requests(), 2);
  // The other way round too.
  let data = answer(&[tagged(rec("Song", &["Band"], 200_000, &[first_album()]), "hard rock 4")]);
  let b = bench(data, group("", &[("Band", "rock 6")]), Vec::new());
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), ROCK);
  assert_eq!(year(&b.one(&the_song(), &YEARS)), Ok(1985));
  assert_eq!(asked(&b), (1, 1, 0));
}

#[test]
fn what_is_known_about_a_genre_is_there_after_a_restart_and_after_the_album_is_written() {
  let data = answer(&[tagged(rec("Song", &["Band"], 200_000, &[first_album()]), "hard rock 4")]);
  let b = bench(data, group("", &[("Band", "rock 6")]), Vec::new());
  let s = the_song();
  let now = b.clock.unix();
  let cache = b.enricher_cache();
  assert_eq!(cache.known_at(&s, &GENRES, now).genre, Part::NotAsked);
  assert!(!cache.kept_at(&s, now).genre);
  let p = b.one(&s, &GENRES);
  assert_eq!(cache.known_at(&s, &GENRES, now), p);
  let kept = cache.kept_at(&s, now);
  assert!(kept.search && kept.genre && kept.year, "{kept:?}");
  // The album was written: the same song, another key.
  let on_album = SongFacts {
    album: "First Album".into(),
    ..s.clone()
  };
  assert_eq!(cache.known_at(&on_album, &GENRES, now).genre, Part::NotAsked);
  cache.carry_over(&s, &on_album);
  assert_eq!(cache.known_at(&on_album, &GENRES, now).genre, p.genre);
  // Votes that were found are kept half a year, what was not found a month.
  let later = |days: i64| now + days * 86_400;
  assert_eq!(
    cache.known_at(&s, &GENRES, later(31)).genre,
    Part::NotAsked,
    "the album had no votes"
  );
  let b = bench(answer(&[]), Vec::new(), Vec::new());
  b.one(&s, &GENRES);
  let cache = b.enricher_cache();
  assert!(cache.kept_at(&s, later(29)).search && !cache.kept_at(&s, later(31)).search);
}

#[test]
fn songs_of_one_album_share_its_question() {
  let cache = Cache::in_memory().unwrap();
  let of = |title: &str, album: &str, id: &str| SongFacts {
    id: id.into(),
    album: album.into(),
    ..song(title, "The Band", 200_000)
  };
  let place = |s: &SongFacts| cache.kept_at(s, 0).album;
  assert_eq!(
    place(&of("A", "First Album", "1")),
    place(&of("B", "First Album (Deluxe Edition)", "2"))
  );
  assert_ne!(place(&of("A", "First Album", "1")), place(&of("B", "Other", "2")));
  assert_ne!(place(&of("A", "", "1")), place(&of("B", "", "2")));
  // A song nobody can ask about takes no request.
  let kept = cache.kept_at(&song("", "", 0), 0);
  assert!(kept.search && kept.year && kept.genre && kept.lyrics);
}

/// MusicBrainz is often busy: the same question again and again, then a pause; nothing of it is remembered.
#[test]
fn a_busy_answer_is_asked_again_and_never_kept() {
  let data = answer(&[rec("Song", &["Band"], 200_000, &[first_album()])]);
  let copy = data.clone();
  let b = Bench::new(move |r, n| match r {
    Request::Recordings { .. } => ok(copy.clone()),
    Request::ReleaseGroup { .. } if n < 4 => later(503, "1"),
    _ => ok(group("hard rock 5", &[("Band", "rock 6")])),
  });
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), ROCK);
  assert_eq!(b.requests(), 5);
  // It never answers: the song has no genre yet, and the next run asks only for the album.
  let busy = Arc::new(AtomicBool::new(true));
  let is_busy = busy.clone();
  let b = Bench::new(move |r, _| match r {
    Request::Recordings { .. } => ok(data.clone()),
    _ if is_busy.load(Ordering::SeqCst) => later(503, "1"),
    _ => ok(group("hard rock 5", &[("Band", "rock 6")])),
  });
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), Err(ReasonCode::ServiceBusy));
  assert_eq!(asked(&b).0, 1);
  busy.store(false, Ordering::SeqCst);
  assert_eq!(genre(&b.one(&the_song(), &GENRES)), ROCK);
  assert_eq!(asked(&b).0, 1, "the search was kept");
}

/// Searches answer, albums never do: each is asked about once, and then MusicBrainz is left alone.
#[test]
fn an_album_that_fails_is_not_asked_about_again_and_several_pause_the_run() {
  let busy = |r: &Request| match r {
    Request::Recordings { title, .. } => {
      let album = rel("Album", &format!("Album {}", &title[..1]), "1985-03-01");
      ok(answer(&[rec(title, &["Band"], 200_000, &[album])]))
    }
    _ => later(503, "1"),
  };
  let everything = Ask {
    years: true,
    albums: true,
    ..GENRES
  };
  // Two songs of one album: one search each, five tries of the album.
  let b = Bench::new(move |r, _| busy(r));
  let (all, _) = b.run(
    &[song("A One", "Band", 200_000), song("A Two", "Band", 200_000)],
    &everything,
  );
  assert!(all.iter().all(|p| genre(p) == Err(ReasonCode::ServiceBusy)));
  assert!(all.iter().all(|p| year(p) == Err(ReasonCode::ServiceBusy)));
  assert_eq!(asked(&b), (2, 5, 0));
  // Albums that fail one after the other: the third ends the run, whatever the searches say.
  let b = Bench::new(move |r, _| busy(r));
  let songs: Vec<SongFacts> = ["A", "B", "C", "D", "E", "F"]
    .iter()
    .map(|t| song(&format!("{t} Song"), "Band", 200_000))
    .collect();
  let (all, report) = b.run(&songs, &everything);
  assert_eq!((all.len(), asked(&b)), (3, (3, 15, 0)));
  let stopped = report.stopped.unwrap();
  assert_eq!((stopped.code, report.not_reached), (StopCode::ServicesOut, 3));
  assert_eq!(report.notes, ["MusicBrainz does not answer properly right now."]);
}

#[test]
fn only_ids_of_musicbrainz_itself_are_sent_for_votes() {
  let b = bench(
    answer(&[rec("Song", &["Band"], 200_000, &[first_album()])]),
    group("", &[]),
    artist("Band", "rock 6"),
  );
  let s = SongFacts {
    album: "SECRETALBUM".into(),
    file_name: "SECRETPATH/SECRETFILE.m4a".into(),
    id: "SECRETID".into(),
    ..the_song()
  };
  b.one(&s, &GENRES);
  let log = b.log.lock().unwrap();
  let urls: Vec<String> = log.iter().map(|(_, r)| r.url()).collect();
  assert_eq!(urls.len(), 3);
  assert!(urls.iter().all(|u| !u.contains("SECRET")), "{urls:?}");
  let id = first_album()["release-group"]["id"].as_str().unwrap().to_string();
  assert_eq!(
    urls[1..],
    [
      format!("https://musicbrainz.org/ws/2/release-group/{id}?inc=genres+artist-credits&fmt=json"),
      format!(
        "https://musicbrainz.org/ws/2/artist/{}?inc=genres&fmt=json",
        artist_id("Band")
      ),
    ]
  );
}

#[test]
fn hostile_votes_never_panic() {
  let odd: Vec<Vec<u8>> = vec![
    b"{}".to_vec(),
    b"[]".to_vec(),
    b"null".to_vec(),
    b"{\"genres\":[{\"name\":7}]}".to_vec(),
    b"{\"genres\":[{\"name\":\"rock\",\"count\":1e99}]}".to_vec(),
    b"{\"id\":\"../x\",\"genres\":[{\"name\":\"rock\",\"count\":9}]}".to_vec(),
    format!(
      "{{\"genres\":[{}]}}",
      vec!["{\"name\":\"rock\",\"count\":9223372036854775807}"; 5000].join(",")
    )
    .into_bytes(),
    b"{\"artist-credit\":[{},{\"artist\":{}},{\"artist\":{\"id\":\"x\"}}],\"secondary-types\":[null]}".to_vec(),
  ];
  for body in odd {
    let shown = String::from_utf8_lossy(&body[..body.len().min(60)]).to_string();
    let mut r = rec("Song", &["Band"], 200_000, &[first_album()]);
    r["tags"] = json!([{"count": -1}, {"name": null, "count": 3}, {"name": "x".repeat(10_000), "count": 3}]);
    let b = bench(answer(&[r]), body.clone(), body);
    let (all, _) = b.run(&[the_song()], &GENRES);
    assert!(genre(&all[0]).is_err(), "{shown}");
  }
}
