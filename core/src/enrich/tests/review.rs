//! What a review got the engine to accept, with made-up answers, and cases in the same spirit. Each
//! of these gave a wrong value once, or could have.

use super::*;

type Want<T> = std::result::Result<T, ReasonCode>;

/// A recording with its own id, so two in one answer stay apart.
fn take(n: usize, title: &str, names: &[&str], length: u64, releases: &[Value]) -> Value {
  let mut r = rec(title, names, length, releases);
  r["id"] = uuid(n).into();
  r
}

fn on_album(album: &str, s: SongFacts) -> SongFacts {
  SongFacts {
    album: album.into(),
    ..s
  }
}

fn in_file(file_name: &str, s: SongFacts) -> SongFacts {
  SongFacts {
    file_name: file_name.into(),
    ..s
  }
}

/// The year proposed for `s` out of these recordings. `first`: every album's own year.
fn year_in(s: &SongFacts, recordings: &[Value], first: i32) -> Want<i32> {
  year(&music(&answer(recordings), first).one(s, &YEARS))
}

/// The album proposed for `s`.
fn album_in(s: &SongFacts, recordings: &[Value], first: i32) -> Want<String> {
  let p = music(&answer(recordings), first).one(s, &YEARS_ALBUMS);
  album(&p).map(String::from)
}

fn lyric(title: &str, artist: &str, album: &str, words: &str) -> Value {
  json!({"trackName": title, "artistName": artist, "albumName": album, "duration": 200.0, "instrumental": false,
         "plainLyrics": words, "syncedLyrics": format!("[00:05.00]{}", words.replace('\n', "\n[00:09.00]"))})
}

fn silent(title: &str, artist: &str) -> Value {
  let mut none = lyric(title, artist, "X", "");
  none["plainLyrics"] = Value::Null;
  none["syncedLyrics"] = Value::Null;
  none["instrumental"] = true.into();
  none
}

/// The lyrics for `s` when `get` answers the direct question and `found` every search.
fn sing(s: &SongFacts, get: Option<&Value>, found: &[&Value]) -> Want<Lyrics> {
  let get = get.map(|g| g.to_string());
  let found = json!(found).to_string();
  let b = Bench::new(move |r, _| match (r, &get) {
    (Request::LyricsGet { .. }, Some(g)) => ok(g.clone()),
    (Request::LyricsGet { .. }, None) => status(404, NOT_FOUND),
    _ => ok(found.clone()),
  });
  lyrics(&b.one(s, &LYRICS)).cloned()
}

fn words(l: &Want<Lyrics>) -> String {
  match l {
    Ok(Lyrics::Timed { lrc }) => lrc.clone(),
    Ok(Lyrics::Plain { text }) => text.clone(),
    other => format!("{other:?}"),
  }
}

const SOLO: &str = "solo line one\nsolo line two";
const DUET: &str = "guest line one\nguest line two";

#[test]
fn a_guest_is_part_of_the_version() {
  let edition = || rel("Album", "Moonlight Edition", "2021");
  let nostalgia = || rel("Album", "Future Nostalgia", "2020");
  let solo = || take(1, "Levitating", &["Dua Lipa"], 200_000, &[nostalgia()]);
  let duet = || take(2, "Levitating", &["Dua Lipa", "DaBaby"], 200_500, &[edition()]);
  let titled = || take(3, "Levitating (feat. DaBaby)", &["Dua Lipa"], 200_500, &[edition()]);
  let plain = |title: &str, artist: &str| song(title, artist, 200_000);
  let with = [
    plain("Levitating (feat. DaBaby)", "Dua Lipa"),
    plain("Levitating (feat.DaBaby)", "Dua Lipa"),
    plain("Levitating ft. DaBaby", "Dua Lipa"),
    plain("Levitating (with DaBaby)", "Dua Lipa"),
    plain("Levitating", "Dua Lipa, DaBaby"),
    plain("Levitating", "Dua Lipa feat. DaBaby"),
    plain("Dua Lipa & DaBaby - Levitating", "Dua Lipa"),
    plain("Dua Lipa - Levitating", "Dua Lipa, DaBaby"),
    plain("Dua Lipa ft. DaBaby - Levitating (Official Video)", "Some Uploader"),
    in_file(
      "Levitating (feat. DaBaby) - Dua Lipa.m4a",
      plain("Levitating", "Dua Lipa"),
    ),
    in_file("Levitating (feat. DaBaby)", plain("Levitating", "Dua Lipa")),
    in_file("Dua Lipa ft. DaBaby - Levitating.m4a", plain("Levitating", "Dua Lipa")),
    on_album("Levitating (feat. DaBaby) - Single", plain("Levitating", "Dua Lipa")),
  ];
  for s in &with {
    let shown = format!("{} / {} / {}", s.title, s.artist, s.file_name);
    let alone = year_in(s, &[solo()], 2020);
    assert!(
      matches!(alone, Err(ReasonCode::NoMatch | ReasonCode::NotKnown)),
      "{shown}: {alone:?}"
    );
    assert_eq!(year_in(s, &[solo(), duet()], 2021), Ok(2021), "{shown}");
    assert_eq!(year_in(s, &[solo(), titled()], 2021), Ok(2021), "{shown}");
  }
  let s = plain("Levitating", "Dua Lipa");
  assert_eq!(year_in(&s, &[duet(), solo()], 2020), Ok(2020));
  assert_eq!(album_in(&s, &[duet(), solo()], 2020), Ok("Future Nostalgia".into()));
  // Only the guest's version is known: taken, but never as sure.
  let p = music(&answer(&[duet()]), 2021).one(&s, &YEARS);
  assert_eq!((year(&p), sureness(&p)), (Ok(2021), Confidence::Medium));
  // Two guests' versions: which one it is cannot be told.
  let single = rel("Single", "Levitating", "2020");
  let other = take(4, "Levitating", &["Dua Lipa", "Madonna"], 200_000, &[single]);
  let both = [duet(), other.clone()];
  assert_eq!(year_in(&s, &both, 2020), Err(ReasonCode::Ambiguous));
  // One guest of two is not enough, and the one with exactly our guest goes before one with more.
  let two = plain("Levitating (feat. DaBaby & Madonna)", "Dua Lipa");
  assert_eq!(year_in(&two, &both, 2020), Err(ReasonCode::NoMatch));
  let club = rel("Album", "Club", "2020");
  let trio = take(5, "Levitating", &["Dua Lipa", "DaBaby", "Madonna"], 200_000, &[club]);
  assert_eq!(year_in(&with[0], &[trio, duet()], 2021), Ok(2021));
  // The comment names the guest, and the uploader is the guest.
  let noted_duet = noted(
    take(6, "Levitating", &["Dua Lipa"], 200_000, &[edition()]),
    "feat. DaBaby",
  );
  assert_eq!(year_in(&s, &[noted_duet, solo()], 2020), Ok(2020));
  let by_guest = plain("Dua Lipa - Levitating", "DaBaby");
  let both = answer(&[solo(), duet()]);
  let b = Bench::new(move |r, _| match r {
    Request::Recordings { title, .. } if title == "Levitating" => ok(both.clone()),
    Request::ReleaseGroup { .. } => ok(group_of(2021)),
    _ => ok(EMPTY),
  });
  assert_eq!(year(&b.one(&by_guest, &YEARS)), Ok(2021));
}

#[test]
fn a_guest_is_part_of_the_lyrics() {
  let solo = lyric("Levitating", "Dua Lipa", "Future Nostalgia", SOLO);
  let duet = lyric("Levitating (feat. DaBaby)", "Dua Lipa", "Future Nostalgia", DUET);
  let credited = lyric("Levitating", "Dua Lipa, DaBaby", "Future Nostalgia", DUET);
  for (title, artist) in [
    ("Levitating (feat. DaBaby)", "Dua Lipa"),
    ("Levitating", "Dua Lipa, DaBaby"),
    ("Levitating (with DaBaby)", "Dua Lipa"),
  ] {
    let s = song(title, artist, 200_000);
    assert_eq!(sing(&s, Some(&solo), &[&solo]), Err(ReasonCode::NoMatch), "{title}");
    for right in [&duet, &credited] {
      assert!(
        words(&sing(&s, None, &[&solo, right])).contains("guest line"),
        "{title}"
      );
      assert!(words(&sing(&s, Some(right), &[])).contains("guest line"), "{title}");
    }
  }
  let s = song("Levitating", "Dua Lipa", 200_000);
  assert!(words(&sing(&s, Some(&solo), &[])).contains("solo line"));
  // With and without a guest, two texts: not settled.
  assert_eq!(sing(&s, None, &[&solo, &duet]), Err(ReasonCode::Ambiguous));
  assert_eq!(sing(&s, Some(&duet), &[&solo]), Err(ReasonCode::Ambiguous));
  // The same text either way: the song.
  let same = lyric(
    "Levitating (feat. DaBaby)",
    "Dua Lipa",
    "X",
    "Solo line one.\nSolo, line two!",
  );
  assert!(words(&sing(&s, None, &[&solo, &same])).contains("olo line"));
  // Only guests' versions: taken when they are one text.
  assert!(words(&sing(&s, Some(&duet), &[&duet, &credited])).contains("guest line"));
  let other = lyric(
    "Levitating (feat. Madonna)",
    "Dua Lipa",
    "X",
    "another line\nand another",
  );
  assert_eq!(sing(&s, None, &[&duet, &other]), Err(ReasonCode::Ambiguous));
  // The timed text counts too, not only the plain one.
  let mut mixed = duet.clone();
  mixed["plainLyrics"] = SOLO.into();
  assert_eq!(sing(&s, None, &[&solo, &mixed]), Err(ReasonCode::Ambiguous));
}

#[test]
fn lyrics_are_asked_for_with_the_guest_first() {
  let s = in_file(
    "SECRET (feat. SECRETGUEST).m4a",
    song("Bad Guy (with Justin Bieber)", "Billie Eilish", 194_000),
  );
  let b = Bench::new(|r, _| match r {
    Request::LyricsSearch { .. } => ok("[]"),
    _ => status(404, NOT_FOUND),
  });
  assert_eq!(lyrics(&b.one(&s, &LYRICS)), Err(ReasonCode::NotKnown));
  let urls: Vec<String> = b.log.lock().unwrap().iter().map(|l| l.1.url()).collect();
  assert!(
    urls[0].contains("/api/get?") && urls[0].contains("Justin%20Bieber"),
    "{urls:?}"
  );
  assert!(
    urls[1].contains("/api/search?") && urls[1].contains("Justin%20Bieber"),
    "{urls:?}"
  );
  assert!(urls[2].contains("track_name=Bad%20Guy&"), "{urls:?}");
  // A guest only the file name knows is never sent.
  assert!(urls.iter().all(|u| !u.contains("SECRET")), "{urls:?}");
}

fn live(n: usize, length: u64, comment: &str, album: &str, date: &str) -> Value {
  let release = rel("Album+Live", album, date);
  noted(take(n, "Song", &["Band"], length, &[release]), comment)
}

#[test]
fn a_live_song_needs_more_than_its_length() {
  let s = |title: &str| song(title, "Band", 200_000);
  let paris = || {
    let comment = "live, 1979-06-01: Le Zenith, Paris, France";
    live(1, 200_000, comment, "Paris 1979", "1980")
  };
  let tokyo = || {
    let comment = "live, 1990-01-01: Budokan, Tokyo, Japan";
    live(2, 200_300, comment, "Budokan", "1991")
  };
  let got = |s: &SongFacts, list: &[Value]| year_in(s, list, 1980);
  for bare in [
    "Song (Live)",
    "Song - Live",
    "Song (Live Version)",
    "Song (Live) [Official Video]",
  ] {
    assert_eq!(got(&s(bare), &[paris()]), Err(ReasonCode::Ambiguous), "{bare}");
  }
  // Words that fit any concert prove nothing, even when the answer has them.
  for empty in [
    "Song (Live in Concert)",
    "Song (Live on Tour)",
    "Song (Band Live)",
    "Song (Live at the Show)",
  ] {
    let vague = live(3, 200_000, "live in concert on tour at the show, Band", "Tour", "1990");
    assert_eq!(got(&s(empty), &[vague]), Err(ReasonCode::Ambiguous), "{empty}");
  }
  let by_file = in_file("Song (Live).m4a", s("Song"));
  assert_eq!(got(&by_file, &[paris()]), Err(ReasonCode::Ambiguous));
  // The year of a remaster is no date of a concert.
  let recent = live(4, 200_000, "live, 2011-05-05: Wembley", "Wembley 2011", "2012");
  for title in ["Song - Live / Remastered 2011", "Song (Live) [2011 Remaster]"] {
    assert_eq!(
      year_in(&s(title), std::slice::from_ref(&recent), 2012),
      Err(ReasonCode::Ambiguous),
      "{title}"
    );
  }
  // A place or a date that agrees.
  for named in [
    "Song (Live in Paris)",
    "Song (Live 1979)",
    "Song - Live at Le Zenith, 1979",
  ] {
    assert_eq!(got(&s(named), &[paris(), tokyo()]), Ok(1980), "{named}");
    assert_eq!(got(&s(named), &[tokyo()]), Err(ReasonCode::NotKnown), "{named}");
  }
  let by_file = in_file("Song (Live in Paris).m4a", s("Song (Live)"));
  assert_eq!(got(&by_file, &[paris(), tokyo()]), Ok(1980));
  // The song's own album settles it, whatever the title says.
  for title in ["Song (Live)", "Song"] {
    for other in ["Live in London", "Live at Hyde Park 1979"] {
      let mine = on_album(other, s(title));
      assert_eq!(
        got(&mine, &[paris(), tokyo()]),
        Err(ReasonCode::NoMatch),
        "{title} / {other}"
      );
    }
  }
  let mine = on_album("Paris 1979", s("Song (Live)"));
  assert_eq!(got(&mine, &[paris(), tokyo()]), Ok(1980));
  // Also a song that names the place, on another album.
  let elsewhere = on_album("Budokan", s("Song (Live in Paris)"));
  assert_eq!(got(&elsewhere, &[paris()]), Err(ReasonCode::NoMatch));
  // One album name, two concerts in brackets.
  let rome = live(3, 200_000, "live", "Band (Live in Rome)", "1984");
  let oslo = on_album("Band (Live in Oslo)", s("Song"));
  assert_eq!(
    year_in(&oslo, std::slice::from_ref(&rome), 1984),
    Err(ReasonCode::NoMatch)
  );
  assert_eq!(
    year_in(&on_album("Band (Live in Rome)", s("Song")), &[rome], 1984),
    Ok(1984)
  );
  // A bare "Live" is never sure, a place may be.
  let sure = |s: &SongFacts| sureness(&music(&answer(&[paris()]), 1980).one(s, &YEARS));
  assert_eq!(sure(&mine), Confidence::Medium);
  assert_eq!(sure(&s("Song (Live in Paris)")), Confidence::High);
}

#[test]
fn live_lyrics_need_more_than_their_length() {
  let s = song("Song (Live)", "Band", 200_000);
  let paris = lyric("Song (Live)", "Band", "Paris 1979", SOLO);
  assert_eq!(sing(&s, Some(&paris), &[&paris]), Err(ReasonCode::Ambiguous));
  assert_eq!(sing(&s, None, &[&paris]), Err(ReasonCode::Ambiguous));
  let mine = |album: &str| on_album(album, s.clone());
  assert_eq!(
    sing(&mine("Tokyo 1990"), Some(&paris), &[&paris]),
    Err(ReasonCode::NoMatch)
  );
  assert!(sing(&mine("Paris 1979"), Some(&paris), &[]).is_ok());
  let body = paris.to_string();
  let b = Bench::new(move |_, _| ok(body.clone()));
  match b.one(&mine("Paris 1979"), &LYRICS).lyrics {
    Part::Found { confidence, .. } => assert_eq!(confidence, Confidence::Medium, "never sure"),
    other => panic!("{other:?}"),
  }
  let placed = song("Song (Live in Paris)", "Band", 200_000);
  let said = lyric("Song (Live in Paris)", "Band", "X", SOLO);
  assert!(sing(&placed, None, &[&said]).is_ok());
  let tokyo = lyric("Song (Live in Tokyo)", "Band", "X", SOLO);
  assert_eq!(sing(&placed, Some(&tokyo), &[&tokyo]), Err(ReasonCode::NoMatch));
  // A song that is live only by its album.
  let quiet = on_album("Live in Rome", song("Song", "Band", 200_000));
  assert_eq!(sing(&quiet, Some(&said), &[&said]), Err(ReasonCode::NoMatch));
  let rome = lyric("Song", "Band", "Live in Rome", SOLO);
  assert!(sing(&quiet, Some(&rome), &[]).is_ok());
}

fn composer(mut recording: Value, says: &str) -> Value {
  recording["artist-credit"][0]["artist"]["disambiguation"] = says.into();
  recording
}

#[test]
fn composers_are_not_the_performer() {
  let fur = "F\u{fc}r Elise";
  let name = "Ludwig van Beethoven";
  let old = || take(1, fur, &[name], 200_000, &[rel("Album", "Piano Recital", "1962")]);
  let new = || take(2, fur, &[name], 200_800, &[rel("Album", "Piano Favourites", "1987")]);
  let s = song("Fur Elise", name, 200_000);
  let refused = Err(ReasonCode::Ambiguous);
  let favourites = on_album("Piano Favourites", s.clone());
  for says in ["German composer", "composer/pianist", "Composer"] {
    assert_eq!(year_in(&s, &[composer(old(), says)], 1962), refused, "{says}");
    let both = [composer(old(), says), composer(new(), says)];
    assert_eq!(year_in(&favourites, &both, 1987), refused, "{says}");
  }
  // Nothing says composer: 25 years and two unrelated albums do.
  let both = [old(), new()];
  assert_eq!(year_in(&s, &both, 1962), refused);
  assert_eq!(album_in(&s, &both, 1962), Err(ReasonCode::Ambiguous));
  // The song's own album picks the recording; an album nobody knows settles nothing.
  assert_eq!(year_in(&favourites, &both, 1987), Ok(1987));
  assert_eq!(year_in(&on_album("Piano Recital", s.clone()), &both, 1962), Ok(1962));
  assert_eq!(year_in(&on_album("Road Songs", s), &both, 1962), refused);
}

#[test]
fn stand_ins_are_nobody() {
  for nobody in [
    "Traditional",
    "[traditional]",
    "Trad.",
    "Anonymous",
    "[anonymous]",
    "Anon.",
    "Unknown",
    "[unknown]",
    "Unknown Artist",
    "No Artist",
    "[no artist]",
    "Various Artists",
    "Various",
    "[Christmas music]",
    "Bing Crosby, Traditional",
    "Artista desconocido",
    "Unbekannt",
  ] {
    let s = song("Silent Night", nobody, 200_000);
    let r = take(
      1,
      "Silent Night",
      &[nobody],
      200_000,
      &[rel("Album", "Christmas", "1935")],
    );
    assert_eq!(year_in(&s, &[r], 1935), Err(ReasonCode::NoArtist), "{nobody}");
    let l = lyric("Silent Night", nobody, "Christmas", SOLO);
    assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::NoArtist), "{nobody}");
  }
  // A stand-in on their side, credited under another name.
  let choir = song("Silent Night", "Folk Choir", 200_000);
  let mut r = take(
    1,
    "Silent Night",
    &["Folk Choir"],
    200_000,
    &[rel("Album", "Christmas", "1935")],
  );
  let by_id = {
    let mut r = r.clone();
    r["artist-credit"][0]["artist"]["id"] = "9be7f096-97ec-4615-8957-8d40b5dcbc41".into();
    r
  };
  assert_eq!(year_in(&choir, &[by_id], 1935), Err(ReasonCode::NoMatch));
  r["artist-credit"][0]["artist"]["name"] = "[traditional]".into();
  assert_eq!(year_in(&choir, &[r], 1935), Err(ReasonCode::NoMatch));
}

#[test]
fn the_songs_own_album_picks_the_recording_with_care() {
  let single = || take(1, "Song", &["Band"], 200_000, &[rel("Single", "Song", "1984")]);
  let first = || take(2, "Song", &["Band"], 200_500, &[rel("Album", "First Album", "1985")]);
  let later = || take(3, "Song", &["Band"], 200_500, &[rel("Album", "Collection", "2005")]);
  let s = song("Song", "Band", 200_000);
  // The single before the album proves the album's year too late.
  let mine = on_album("First Album", s.clone());
  assert_eq!(year_in(&mine, &[single(), first()], 1985), Err(ReasonCode::Unsure));
  assert_eq!(year_in(&s, &[single(), first()], 1984), Ok(1984));
  // A remaster on a later album is the old recording.
  let mine = on_album("Collection", s.clone());
  let remaster = noted(later(), "2005 remaster");
  assert_eq!(year_in(&mine, &[remaster, first()], 2005), Err(ReasonCode::Unsure));
  // A compilation's recording with a later year of its own: not the song's year.
  let hits = rel("Album+Compilation", "Hits", "1999");
  let mixed = take(4, "Song", &["Band"], 200_000, &[hits, rel("Album", "Again", "1999")]);
  let mine = on_album("Hits", s);
  assert_eq!(year_in(&mine, &[mixed, first()], 1999), Err(ReasonCode::Unsure));
}

#[test]
fn a_year_known_to_be_one_too_late_is_refused() {
  let s = song("Song", "Band", 200_000);
  let first = || rel("Album", "First Album", "1985");
  let sampler = rel("Album+Compilation", "Sampler", "1984");
  let r = take(1, "Song", &["Band"], 200_000, &[sampler, first()]);
  assert_eq!(year_in(&s, &[r], 1985), Err(ReasonCode::Unsure));
  let short = take(2, "Song", &["Band"], 215_000, &[rel("Single", "Song", "1984")]);
  let r = take(1, "Song", &["Band"], 200_000, &[first()]);
  assert_eq!(year_in(&s, &[r, short], 1985), Err(ReasonCode::Unsure));
}

#[test]
fn an_album_is_checked_also_when_a_single_shares_its_year() {
  let s = song("Song", "Band", 200_000);
  let old = rel("Album", "Old Album", "2011");
  let r = take(
    1,
    "Song",
    &["Band"],
    200_000,
    &[rel("Single", "Song", "2011"), old.clone()],
  );
  let b = music(&answer(std::slice::from_ref(&r)), 1976);
  assert_eq!(year(&b.one(&s, &YEARS)), Err(ReasonCode::Unsure));
  let id = old["release-group"]["id"].as_str().unwrap().to_string();
  assert_eq!(b.log.lock().unwrap()[1].1, Request::ReleaseGroup { id });
  let b = music(&answer(&[r]), 2011);
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(2011));
  assert_eq!(b.requests(), 2);
}

#[test]
fn an_instrumental_answer_needs_a_second_look() {
  let s = song("Song", "Band", 200_000);
  let none = silent("Song", "Band");
  let sung = lyric("Song", "Band", "Y", SOLO);
  assert!(words(&sing(&s, Some(&none), &[&none, &sung])).contains("solo line"));
  assert_eq!(sing(&s, Some(&none), &[&none]), Ok(Lyrics::Instrumental));
  assert_eq!(sing(&s, Some(&none), &[]), Ok(Lyrics::Instrumental));
  // Words that cannot be used are words all the same.
  let mut broken = sung.clone();
  broken["syncedLyrics"] = Value::Null;
  broken["plainLyrics"] = "<html>la la".into();
  assert_eq!(sing(&s, Some(&none), &[&broken]), Err(ReasonCode::BadAnswer));
  // The guest's version has words, the solo one is said to have none.
  let duet = lyric("Song (feat. Guest)", "Band", "Z", DUET);
  assert_eq!(sing(&s, Some(&none), &[&duet]), Err(ReasonCode::Ambiguous));
  // Kept for 30 days, where words are kept for 180.
  for (entry, again) in [(none, 2), (sung, 0)] {
    let b = Bench::new(move |r, _| match r {
      Request::LyricsGet { .. } => ok(entry.to_string()),
      _ => ok("[]"),
    });
    assert!(lyrics(&b.one(&s, &LYRICS)).is_ok());
    let before = b.requests();
    b.clock.days.store(29, Ordering::SeqCst);
    b.one(&s, &LYRICS);
    assert_eq!(b.requests(), before);
    b.clock.days.store(31, Ordering::SeqCst);
    b.one(&s, &LYRICS);
    assert_eq!(b.requests(), before + again);
  }
}

#[test]
fn a_wait_the_service_asked_for_is_never_lost() {
  let songs = [song("Song One", "Band", 200_000), song("Song Two", "Band", 200_000)];
  let times = |b: &Bench| -> Vec<u64> { b.log.lock().unwrap().iter().map(|l| l.0).collect() };
  // The song fails for good: the next one still waits.
  let b = Bench::new(|_, n| if n < 3 { later(429, "40") } else { ok(EMPTY) });
  b.run(&songs, &YEARS);
  let t = times(&b);
  assert!(t[3] >= t[2] + 40_000, "{t:?}");
  // The run is cancelled while the answer is on its way: the next run still waits.
  for (code, wish, wait) in [(503, "50", 50_000), (429, "600", 600_000)] {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let b = Bench::new(move |_, n| {
      flag.store(n == 0, Ordering::SeqCst);
      if n == 0 {
        later(code, wish)
      } else {
        ok(EMPTY)
      }
    });
    let report = b.enricher.run(&songs, &YEARS, &cancel, &mut |_, _| {});
    assert!(report.stopped.is_some() && b.requests() == 1);
    cancel.store(false, Ordering::SeqCst);
    let start = b.clock.now_ms();
    b.enricher.run(&songs, &YEARS, &cancel, &mut |_, _| {});
    let t = times(&b);
    assert!(t.iter().skip(1).all(|t| *t >= start + wait - 200), "{t:?}");
  }
  // Other refusals can ask for a wait too, and the later of two waits counts.
  let b = Bench::new(|_, n| if n == 0 { later(500, "45") } else { ok(EMPTY) });
  b.run(&songs[..1], &YEARS);
  assert!(times(&b)[1] >= 45_000);
  let b = Bench::new(|_, _| later(403, "7200"));
  b.run(&songs, &YEARS);
  b.clock.now.fetch_add(3_700_000, Ordering::SeqCst);
  b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 1, "two hours were asked for, not one");
  let b = Bench::new(|_, _| later(404, "600"));
  b.run(&songs, &YEARS);
  assert_eq!(b.requests(), 1, "also with an answer that counts");
}

#[test]
fn overlong_texts_are_refused_before_they_are_read() {
  let long = "a".repeat(501);
  let b = music(EMPTY, 1985);
  let titled = song(&long, "Band", 200_000);
  assert_eq!(year(&b.one(&titled, &YEARS)), Err(ReasonCode::NoTitle));
  let credited = song("Song", &long, 200_000);
  assert_eq!(year(&b.one(&credited, &YEARS)), Err(ReasonCode::NoArtist));
  assert_eq!(b.requests(), 0);
  let first = || rel("Album", "First Album", "1985");
  let s = song("Song", "Band", 200_000);
  let padded = format!("Song{}", " (Remastered)".repeat(60));
  let r = take(1, &padded, &["Band"], 200_000, &[first()]);
  assert_eq!(year_in(&s, &[r], 1985), Err(ReasonCode::NotKnown));
  let noisy = noted(take(2, "Song", &["Band"], 200_000, &[first()]), &"remaster ".repeat(60));
  assert_eq!(year_in(&s, &[noisy], 1985), Err(ReasonCode::NotKnown));
  let l = lyric(&padded, "Band", "X", SOLO);
  assert_eq!(sing(&s, None, &[&l]), Err(ReasonCode::NoMatch));
}

#[test]
fn oversized_pages_are_refused() {
  let s = song("Song", "Band", 200_000);
  let a = rel("Album", "A", "1985");
  let many: Vec<Value> = (0..101)
    .map(|n| take(n, "Song", &["Band"], 200_000, std::slice::from_ref(&a)))
    .collect();
  assert_eq!(year_in(&s, &many, 1985), Err(ReasonCode::BadAnswer));
  assert_eq!(year_in(&s, &many[..100], 1985), Ok(1985));
  let tiny = json!({"status": "Official", "title": "A", "date": "1985"});
  let heavy = take(1, "Song", &["Band"], 200_000, &vec![tiny; 2001]);
  assert_eq!(year_in(&s, &[heavy], 1985), Err(ReasonCode::BadAnswer));
  let request = Request::Recordings {
    title: "Song".into(),
    artist: "Band".into(),
    from_ms: 0,
    to_ms: 1,
    studio: true,
    offset: 0,
  };
  assert_eq!(request.max_bytes(), 2 << 20);
}

/// A bench whose permission can be taken back, at request number `at` or at a moment in time.
fn bench_with_switch(
  at: usize,
  left: Switches,
  answer: impl Fn(&Request, usize) -> Answer + Send + Sync + 'static,
) -> Bench {
  let (clock, log) = (Arc::new(TestClock::default()), Log::default());
  let allowed = allowed();
  let off = allowed.off_switch();
  let fake = Fake {
    answer: move |r: &Request, n: usize| {
      if n + 1 == at {
        off.apply(&left);
      }
      answer(r, n)
    },
    clock: clock.clone(),
    log: log.clone(),
  };
  Bench {
    enricher: Enricher::with_parts(allowed, Box::new(fake), clock.clone(), Cache::in_memory().unwrap()),
    clock,
    log,
  }
}

#[test]
fn switching_off_ends_a_run_under_way() {
  let songs: Vec<SongFacts> = (0..20)
    .map(|i| song(&format!("Song {i} of Many"), "Band", 200_000))
    .collect();
  let on = Switches {
    online_lookups: true,
    musicbrainz: true,
    lrclib: true,
  };
  let nothing = |r: &Request, _: usize| match r.service() {
    Service::Musicbrainz => ok(EMPTY),
    Service::Lrclib => status(404, NOT_FOUND),
  };
  // The main switch, and both services one by one: no request after the one under way.
  for left in [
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
    let b = bench_with_switch(4, left, nothing);
    let (all, report) = b.run(&songs, &Ask::missing());
    assert_eq!(report.stopped.unwrap().code, StopCode::SwitchedOff);
    assert_eq!((b.requests(), all.len(), report.not_reached), (4, 1, 19));
  }
  // Also during a long wait.
  let b = bench_with_switch(1, Switches::default(), |_, _| later(503, "60"));
  let (_, report) = b.run(&songs, &YEARS);
  assert_eq!(report.stopped.unwrap().code, StopCode::SwitchedOff);
  assert!(b.requests() == 1 && b.clock.now_ms() < 1_000);
  assert_eq!(
    b.enricher.one(&songs[0], &YEARS, &b.clock.cancel).map_err(|s| s.code),
    Err(StopCode::SwitchedOff)
  );
  // One service: the other goes on, and nothing that was not asked is kept as an answer.
  let left = Switches {
    musicbrainz: false,
    ..on
  };
  let b = bench_with_switch(4, left, nothing);
  let (all, report) = b.run(&songs, &Ask::missing());
  assert_eq!((all.len(), report.stopped), (20, None));
  assert_eq!(year(&all[5]), Err(ReasonCode::ServiceOff));
  assert!(all.iter().all(|p| lyrics(p) == Err(ReasonCode::NotKnown)));
  let asked = b.log.lock().unwrap();
  let years = asked.iter().filter(|l| l.1.service() == Service::Musicbrainz);
  assert_eq!(years.count(), 2);
  // It takes back, it never gives: switching on again needs a new permission.
  let allowed = allowed();
  let off = allowed.off_switch();
  off.apply(&Switches { lrclib: false, ..on });
  off.clone().apply(&on);
  assert!(allowed.service(Service::Musicbrainz) && !allowed.service(Service::Lrclib));
}

#[test]
fn famous_songs_that_invite_a_wrong_value() {
  let live_at = |n: usize, title: &str, by: &str, comment: &str, album: &str, date: &str| {
    noted(
      take(n, title, &[by], 200_000, &[rel("Album+Live", album, date)]),
      comment,
    )
  };
  let studio = |n: usize, title: &str, by: &str, album: &str, date: &str| {
    take(n, title, &[by], 200_000, &[rel("Album", album, date)])
  };
  let tag = |title: &str, by: &str, album: &str| on_album(album, song(title, by, 200_000));

  // 1. The duet's tag, and a version one of the two sang alone.
  let alone = studio(1, "Under Pressure", "Queen", "Rock Nights", "1986");
  let duet = take(
    2,
    "Under Pressure",
    &["Queen", "David Bowie"],
    200_900,
    &[rel("Album", "Hot Space", "1982")],
  );
  for by in [
    "Queen, David Bowie",
    "Queen & David Bowie",
    "Queen feat. David Bowie",
    "David Bowie, Queen",
  ] {
    let s = tag("Under Pressure", by, "");
    assert_eq!(
      year_in(&s, std::slice::from_ref(&alone), 1986),
      Err(ReasonCode::NoMatch),
      "{by}"
    );
  }
  let s = tag("Under Pressure", "Queen, David Bowie", "");
  assert_eq!(year_in(&s, &[alone, duet], 1982), Ok(1982));

  // 2. A plain title on a re-recorded album.
  let first = studio(1, "22", "Taylor Swift", "Red", "2012");
  let again = studio(
    2,
    "22 (Taylor's Version)",
    "Taylor Swift",
    "Red (Taylor's Version)",
    "2021",
  );
  let s = tag("22", "Taylor Swift", "Red (Taylor's Version)");
  assert_eq!(
    year_in(&s, std::slice::from_ref(&first), 2012),
    Err(ReasonCode::NotKnown)
  );
  assert_eq!(year_in(&s, &[first, again], 2021), Ok(2021));
  let l = lyric("22", "Taylor Swift", "Red", SOLO);
  assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::NoMatch));

  // 3. A concert album whose title never says "live", and the studio song of the same length.
  for album in ["MTV Unplugged in New York", "The Concert in Central Park"] {
    let s = tag("About a Girl", "Nirvana", album);
    let r = studio(1, "About a Girl", "Nirvana", "Bleach", "1989");
    assert_eq!(year_in(&s, &[r], 1989), Err(ReasonCode::NotKnown), "{album}");
    let l = lyric("About a Girl", "Nirvana", "Bleach", SOLO);
    assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::NoMatch), "{album}");
  }

  // 4. Two concerts of the same song in nearly the same length.
  let sine = live_at(
    1,
    "Hallelujah",
    "Jeff Buckley",
    "live, 1993: Sin-e, New York",
    "Sin-e",
    "1993",
  );
  let mystery = live_at(
    2,
    "Hallelujah",
    "Jeff Buckley",
    "live, 1995: Grenoble",
    "Mystery White Boy",
    "2000",
  );
  let s = tag("Hallelujah (Live)", "Jeff Buckley", "Mystery White Boy");
  assert_eq!(year_in(&s, std::slice::from_ref(&sine), 1993), Err(ReasonCode::NoMatch));
  assert_eq!(year_in(&s, &[sine.clone(), mystery.clone()], 2000), Ok(2000));
  let s = tag("Hallelujah (Live in Sydney)", "Jeff Buckley", "");
  assert_eq!(year_in(&s, &[sine, mystery], 1993), Err(ReasonCode::NotKnown));

  // 5. The same singer, thirty years between two studio recordings.
  let young = studio(1, "The Lady Is a Tramp", "Frank Sinatra", "A Swingin' Affair", "1957");
  let old = studio(2, "The Lady Is a Tramp", "Frank Sinatra", "Duets", "1993");
  let s = tag("The Lady Is a Tramp", "Frank Sinatra", "");
  assert_eq!(
    year_in(&s, &[young.clone(), old.clone()], 1957),
    Err(ReasonCode::Ambiguous)
  );
  let s = tag("The Lady Is a Tramp", "Frank Sinatra", "Duets");
  assert_eq!(year_in(&s, &[young, old], 1993), Ok(1993));

  // 6. The artist tag names who wrote it.
  let canon = composer(
    studio(1, "Canon in D", "Johann Pachelbel", "Baroque Hits", "1968"),
    "German Baroque composer and organist",
  );
  let s = tag("Canon in D", "Johann Pachelbel", "Baroque Hits");
  assert_eq!(year_in(&s, &[canon], 1968), Err(ReasonCode::Ambiguous));
  let s = tag("House of the Rising Sun", "Traditional, The Animals", "");
  let r = studio(1, "House of the Rising Sun", "The Animals", "The Animals", "1964");
  assert_eq!(year_in(&s, &[r], 1964), Err(ReasonCode::NoArtist));

  // 7. One guest, or that guest and one more.
  let single = |n: usize, names: &[&str], title: &str, date: &str| {
    take(n, "Despacito", names, 200_000, &[rel("Single", title, date)])
  };
  let with_one = single(1, &["Luis Fonsi", "Daddy Yankee"], "Despacito", "2017");
  let with_two = single(
    2,
    &["Luis Fonsi", "Daddy Yankee", "Justin Bieber"],
    "Despacito 2",
    "2016",
  );
  let both = [with_two.clone(), with_one];
  let s = tag("Despacito", "Luis Fonsi", "");
  assert_eq!(year_in(&s, &both, 2017), Err(ReasonCode::Ambiguous));
  let s = tag("Despacito (feat. Daddy Yankee)", "Luis Fonsi", "");
  assert_eq!(year_in(&s, &both, 2017), Ok(2017));
  let s = tag("Despacito", "Luis Fonsi, Daddy Yankee, Justin Bieber", "");
  assert_eq!(year_in(&s, &both[1..], 2017), Err(ReasonCode::NoMatch));

  // 8. "Remix" without a name fits every remix.
  let s = tag("Old Town Road (Remix)", "Lil Nas X", "");
  let l = lyric("Old Town Road (Diplo Remix)", "Lil Nas X", "X", DUET);
  assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::NoMatch));
  let r = take(
    1,
    "Old Town Road (Diplo remix)",
    &["Lil Nas X"],
    200_000,
    &[rel("Single+Remix", "Diplo", "2019")],
  );
  assert_eq!(year_in(&s, &[r], 2019), Err(ReasonCode::NotKnown));

  // 9. On its album the song is a demo; the well known recording is elsewhere.
  let known = studio(1, "Imagine", "John Lennon", "Imagine", "1971");
  let demo = noted(
    studio(2, "Imagine", "John Lennon", "The Home Tapes", "1998"),
    "home demo",
  );
  let s = tag("Imagine", "John Lennon", "The Home Tapes");
  assert_eq!(year_in(&s, &[known, demo], 1971), Err(ReasonCode::NoMatch));

  // 10. A title every album of theirs could have, with another album's words.
  let s = tag("Intro", "The xx", "xx");
  let l = lyric("Intro", "The xx", "Another Album", SOLO);
  assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::Ambiguous));
  let l = lyric("Intro", "The xx", "xx (Deluxe Edition)", SOLO);
  assert!(sing(&s, Some(&l), &[]).is_ok());

  // 11. The guest put the video up, and the other singer's own version comes first.
  let s = tag("Eminem - Love the Way You Lie", "Rihanna", "");
  let solo = lyric("Love the Way You Lie", "Eminem", "X", SOLO);
  let duet = lyric("Love the Way You Lie (feat. Rihanna)", "Eminem", "X", DUET);
  let title = "Love the Way You Lie";
  let heard = sing(&s, Some(&solo), &[&solo, &duet]);
  assert!(words(&heard).contains("guest line"), "{heard:?}");
  let list = answer(&[
    studio(1, title, "Eminem", "Demos", "2009"),
    take(
      2,
      title,
      &["Eminem", "Rihanna"],
      200_000,
      &[rel("Album", "Recovery", "2010")],
    ),
  ]);
  let b = Bench::new(move |r, _| match r {
    Request::Recordings { artist, .. } if artist == "Eminem" => ok(list.clone()),
    Request::ReleaseGroup { .. } => ok(group_of(2010)),
    _ => ok(EMPTY),
  });
  assert_eq!(year(&b.one(&s, &YEARS)), Ok(2010));

  // 12. The guest is the lead of another song of that name.
  let s = tag("Walk This Way", "Aerosmith", "");
  let rap = take(
    1,
    "Walk This Way",
    &["Run-D.M.C.", "Aerosmith"],
    200_000,
    &[rel("Album", "Raising Hell", "1986")],
  );
  assert_eq!(year_in(&s, &[rap], 1986), Err(ReasonCode::NoMatch));
  let l = lyric("Walk This Way", "Run-D.M.C. feat. Aerosmith", "Raising Hell", DUET);
  assert_eq!(sing(&s, Some(&l), &[&l]), Err(ReasonCode::NoMatch));

  // 13. One part of a song in parts.
  let s = tag("Another Brick in the Wall, Pt. 2", "Pink Floyd", "The Wall");
  let part = studio(1, "Another Brick in the Wall, Part 1", "Pink Floyd", "The Wall", "1979");
  assert_eq!(year_in(&s, &[part], 1979), Err(ReasonCode::NotKnown));

  // 14. A later single of an old album's song, and the album's old year behind it.
  let s = tag("Don't Stop Believin'", "Journey", "");
  let r = take(
    1,
    "Don't Stop Believin'",
    &["Journey"],
    200_000,
    &[rel("Single", "Believin'", "2009"), rel("Album", "Escape", "2009")],
  );
  assert_eq!(year_in(&s, &[r], 1981), Err(ReasonCode::Unsure));
}
