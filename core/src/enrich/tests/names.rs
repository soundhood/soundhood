//! Who a song from a video is by, asked of MusicBrainz: the title and artist the offline rules are not certain of.
//! Every name here is made up.

use super::*;

const NAMES: Ask = Ask {
  years: false,
  albums: false,
  lyrics: false,
  genres: false,
  names: true,
  recheck_years: false,
};
const ALL: Ask = Ask {
  years: true,
  albums: true,
  ..NAMES
};

const UPLOADER: &str = "Some Uploader";
const LENGTH: u64 = 201_000;

fn names(title: &str, artist: &str) -> Names {
  Names {
    title: title.into(),
    artist: artist.into(),
  }
}

/// A video's song with what the offline rules offer for it: the left side as the artist, and the other way round.
fn video(title: &str) -> SongFacts {
  let (l, r) = title.split_once(" - ").unwrap();
  SongFacts {
    from_link: true,
    offer: Some(Offer {
      names: names(r, l),
      other_way: Some(names(l, r)),
      reason: "The title looks like artist and song.".into(),
    }),
    ..song(title, UPLOADER, LENGTH)
  }
}

/// Answers a question for recordings only with those by the artist that is asked for, as the service does.
fn knows(all: Vec<(&'static str, Value)>) -> Bench {
  Bench::new(move |r, _| match r {
    Request::Recordings { title, artist, .. } => {
      let fits = |(by, rec): &&(&str, Value)| by == artist && rec["title"].as_str().unwrap().starts_with(title);
      let found: Vec<Value> = all.iter().filter(fits).map(|a| a.1.clone()).collect();
      ok(answer(&found))
    }
    Request::ReleaseGroup { .. } => ok(group_of(1998)),
    _ => status(404, NOT_FOUND),
  })
}

fn on_album(title: &str, names: &[&str], length: u64) -> Value {
  rec(title, names, length, &[rel("Album", "The Long Field", "1998-03-01")])
}

fn cold_river() -> Vec<(&'static str, Value)> {
  vec![("Harlow Pine", on_album("Cold River", &["Harlow Pine"], LENGTH - 1000))]
}

fn found(p: &Proposal) -> Option<(&Names, Confidence)> {
  match &p.names {
    Part::Found { value, confidence, .. } => Some((value, *confidence)),
    _ => None,
  }
}

fn no_names(p: &Proposal) -> ReasonCode {
  match &p.names {
    Part::Nothing { reason } => reason.code,
    other => panic!("{other:?}"),
  }
}

#[test]
fn the_artist_is_confirmed_whichever_side_of_the_dash_it_is_on() {
  let want = names("Cold River", "Harlow Pine");
  // The song as it is, the offer, the uploader's own name.
  let b = knows(cold_river());
  let p = b.one(&video("Harlow Pine - Cold River"), &NAMES);
  assert_eq!(found(&p), Some((&want, Confidence::High)), "{:?}", p.names);
  assert_eq!(b.requests(), 3);
  assert!(p.has_changes());
  // The other way round takes one more.
  let b = knows(cold_river());
  let p = b.one(&video("Cold River - Harlow Pine"), &NAMES);
  assert_eq!(found(&p), Some((&want, Confidence::High)), "{:?}", p.names);
  assert_eq!(b.requests(), 4);
  // The video's own spelling stays.
  let b = knows(vec![("HARLOW PINE", on_album("cold river", &["Harlow Pine"], LENGTH))]);
  let p = b.one(&video("HARLOW PINE - cold river"), &NAMES);
  assert_eq!(found(&p).map(|f| f.0.clone()), Some(names("cold river", "HARLOW PINE")));
}

#[test]
fn what_the_service_does_not_know_changes_nothing() {
  let b = knows(Vec::new());
  let s = video("Harlow Pine - Cold River");
  let (all, report) = b.run(std::slice::from_ref(&s), &ALL);
  assert_eq!(no_names(&all[0]), ReasonCode::NotKnown);
  assert_eq!(year(&all[0]), Err(ReasonCode::NotKnown));
  assert_eq!((report.progress.names, report.progress.years), (0, 0));
  // The song as it is and both ways; the year asks nothing that was asked already.
  assert_eq!(b.requests(), 3);
  // Too far off in length, and by somebody else of that title.
  for (by, recording) in [
    ("Harlow Pine", on_album("Cold River", &["Harlow Pine"], LENGTH + 6000)),
    ("Harlow Pine", on_album("Cold River", &["Juna Vale"], LENGTH)),
  ] {
    let p = knows(vec![(by, recording)]).one(&s, &NAMES);
    assert_eq!(no_names(&p), ReasonCode::NoMatch);
  }
}

#[test]
fn a_singer_with_a_version_of_their_own_keeps_the_song() {
  // Any length near it, and a live one too.
  for own in [
    on_album("Cold River", &[UPLOADER], LENGTH + 20_000),
    rec("Cold River (Live)", &[UPLOADER], LENGTH, &[]),
  ] {
    let mut all = cold_river();
    all.push((UPLOADER, own));
    let b = knows(all);
    let p = b.one(&video("Harlow Pine - Cold River"), &ALL);
    assert_eq!(p.names, Part::AlreadyRight);
    // The rest as for the song as it is: an artist read out of the title is never sure.
    assert_eq!((year(&p), sureness(&p)), (Ok(1998), Confidence::Medium));
  }
  // The whole title is a song of the uploader: one question, and its answer serves the year.
  let whole = on_album("Harlow Pine - Cold River", &[UPLOADER], LENGTH);
  let b = knows(vec![(UPLOADER, whole)]);
  let p = b.one(&video("Harlow Pine - Cold River"), &ALL);
  assert_eq!((&p.names, year(&p)), (&Part::AlreadyRight, Ok(1998)));
  let asked = b
    .log
    .lock()
    .unwrap()
    .iter()
    .filter(|r| matches!(r.1, Request::Recordings { .. }))
    .count();
  assert_eq!(asked, 1);
}

#[test]
fn a_singer_behind_a_channels_name_is_left_to_the_user() {
  let theirs = |by: &'static str, artists: &[&str]| (by, on_album("Cold River", artists, LENGTH + 4000));
  let tagged = |artist: &str| SongFacts {
    artist: artist.into(),
    ..video("Harlow Pine - Cold River")
  };
  for channel in [
    "Juna Vale Music",
    "JunaValeVEVO",
    "Juna Vale Covers",
    "Juna Vale Guitar",
    "Juna Vale Music Official",
    "JunaValeMusic",
    "JunaVale",
  ] {
    let s = tagged(channel);
    let b = knows([cold_river(), vec![theirs("Juna Vale", &["Juna Vale"])]].concat());
    let p = b.one(&s, &ALL);
    let confidence = found(&p).map(|f| f.1);
    assert_eq!(confidence, Some(Confidence::Medium), "{channel}: {:?}", p.names);
    assert!(
      p.names.sure().is_none() && sureness(&p) != Confidence::High,
      "{channel}"
    );
    // Nobody of that name has the song: sure, after one question more.
    let b = knows(cold_river());
    let p = b.one(&s, &NAMES);
    let confidence = found(&p).map(|f| f.1);
    assert_eq!((confidence, b.requests()), (Some(Confidence::High), 4), "{channel}");
  }
  // The artist's own channel is no other singer, and neither is it asked about.
  let b = knows(cold_river());
  let p = b.one(&tagged("Harlow Pine Music"), &NAMES);
  assert_eq!(
    (found(&p).map(|f| f.1), b.requests()),
    (Some(Confidence::High), 3),
    "{:?}",
    p.names
  );
  // "Music" can be a name's own word: the whole name comes first.
  let b = knows([cold_river(), vec![theirs("Juna Vale Music", &["Juna Vale Music"])]].concat());
  assert_eq!(b.one(&tagged("Juna Vale Music"), &NAMES).names, Part::AlreadyRight);
}

#[test]
fn an_uploader_who_is_on_the_song_is_not_dropped_unasked() {
  let with = |names: &[&str]| (UPLOADER, on_album("Cold River", names, LENGTH));
  let mut guest = on_album("Cold River (feat. Some Uploader)", &["Harlow Pine"], LENGTH);
  guest["artist-credit"][0]["joinphrase"] = "".into();
  for theirs in [with(&["Harlow Pine", UPLOADER]), (UPLOADER, guest)] {
    let b = knows([cold_river(), vec![theirs]].concat());
    let p = b.one(&video("Harlow Pine - Cold River"), &NAMES);
    assert_eq!(found(&p).map(|f| f.1), Some(Confidence::Medium), "{:?}", p.names);
  }
  // The title names them too, so they stay.
  let mut two = on_album("Cold River", &["Harlow Pine", UPLOADER], LENGTH);
  two["artist-credit"][0]["joinphrase"] = " & ".into();
  let b = knows(vec![("Harlow Pine & Some Uploader", two.clone()), (UPLOADER, two)]);
  let p = b.one(&video("Harlow Pine & Some Uploader - Cold River"), &NAMES);
  assert_eq!(found(&p).map(|f| f.1), Some(Confidence::High), "{:?}", p.names);
}

#[test]
fn the_tags_own_artist_spelled_out_is_nobody_else() {
  // "HarlowPineVEVO" is Harlow Pine: their own recording confirms the name, it does not speak against it.
  let s = SongFacts {
    artist: "HarlowPineVEVO".into(),
    offer: Some(Offer {
      names: names("1987", "Harlow Pine"),
      other_way: None,
      reason: String::new(),
    }),
    ..video("Harlow Pine - 1987")
  };
  let b = knows(vec![("Harlow Pine", on_album("1987", &["Harlow Pine"], LENGTH))]);
  let p = b.one(&s, &NAMES);
  assert_eq!(found(&p), Some((&names("1987", "Harlow Pine"), Confidence::High)));
  assert_eq!(b.requests(), 1);
  // Without an artist tag there is nobody to ask about either.
  let s = SongFacts {
    artist: String::new(),
    ..video("Harlow Pine - Cold River")
  };
  let b = knows(cold_river());
  let p = b.one(&s, &NAMES);
  assert_eq!((found(&p).map(|f| f.1), b.requests()), (Some(Confidence::High), 1));
}

#[test]
fn a_cover_a_karaoke_track_and_a_live_recording_are_never_sure() {
  for (title, theirs) in [
    ("Cold River (Cover)", "Cold River"),
    ("Cold River (Cover)", "Cold River (cover)"),
    ("Cold River (Karaoke Version)", "Cold River (karaoke)"),
    ("Cold River (Instrumental)", "Cold River (instrumental)"),
    ("Cold River (Slowed)", "Cold River (slowed)"),
  ] {
    let b = knows(vec![("Harlow Pine", on_album(theirs, &["Harlow Pine"], LENGTH))]);
    let p = b.one(&video(&format!("Harlow Pine - {title}")), &NAMES);
    assert_eq!((no_names(&p), b.requests()), (ReasonCode::Unsure, 0), "{title}");
  }
  // The file says it, not the title.
  let s = SongFacts {
    file_name: "Harlow Pine - Cold River (Karaoke).m4a".into(),
    ..video("Harlow Pine - Cold River")
  };
  assert_eq!(no_names(&knows(cold_river()).one(&s, &NAMES)), ReasonCode::NotKnown);
  for title in ["Cold River (Live at Pinewood Hall)", "Cold River (Nightowl Remix)"] {
    let b = knows(vec![("Harlow Pine", on_album(title, &["Harlow Pine"], LENGTH))]);
    let p = b.one(&video(&format!("Harlow Pine - {title}")), &NAMES);
    assert_eq!(
      found(&p).map(|f| f.1),
      Some(Confidence::Medium),
      "{title}: {:?}",
      p.names
    );
  }
}

#[test]
fn a_detail_only_the_answer_has_is_for_the_user_to_see() {
  let guest = on_album("Cold River", &["Harlow Pine", "Juna Vale"], LENGTH);
  let comment = noted(
    on_album("Cold River", &["Harlow Pine"], LENGTH),
    "quiet take nobody knows",
  );
  for recording in [guest, comment] {
    let b = knows(vec![("Harlow Pine", recording)]);
    let p = b.one(&video("Harlow Pine - Cold River"), &NAMES);
    assert_eq!(found(&p).map(|f| f.1), Some(Confidence::Medium), "{:?}", p.names);
    assert_eq!(p.names.sure(), None);
  }
  let mut two = on_album("Cold River", &["Harlow Pine", "Juna Vale"], LENGTH);
  two["artist-credit"][0]["joinphrase"] = " & ".into();
  // Both named before the dash, it is no detail, whether they are two artists or one band.
  for recording in [two, on_album("Cold River", &["Harlow Pine & Juna Vale"], LENGTH)] {
    let b = knows(vec![("Harlow Pine & Juna Vale", recording)]);
    let p = b.one(&video("Harlow Pine & Juna Vale - Cold River"), &NAMES);
    assert_eq!(found(&p).map(|f| f.1), Some(Confidence::High), "{:?}", p.names);
  }
  // Whoever wrote the music plays it least of all.
  let mut by_composer = on_album("Cold River", &["Harlow Pine"], LENGTH);
  by_composer["artist-credit"][0]["artist"]["disambiguation"] = "composer".into();
  let p = knows(vec![("Harlow Pine", by_composer)]).one(&video("Harlow Pine - Cold River"), &NAMES);
  assert_eq!(no_names(&p), ReasonCode::Ambiguous);
}

#[test]
fn the_rest_is_about_the_song_as_it_is_now_known_to_be() {
  let s = video("Harlow Pine - Cold River");
  let b = knows(cold_river());
  let p = b.one(&s, &ALL);
  assert_eq!((year(&p), sureness(&p)), (Ok(1998), Confidence::High));
  assert_eq!(album(&p), Ok("The Long Field"));
  // Three searches and the album's own first year.
  assert_eq!(b.requests(), 4);
  // Asked for without the names it is as it always was.
  let p = knows(cold_river()).one(&s, &YEARS);
  assert_eq!(
    (&p.names, year(&p), sureness(&p)),
    (&Part::NotAsked, Ok(1998), Confidence::Medium)
  );
}

/// A song of a link and the same one from elsewhere, `off` longer than its recordings.
fn year_of_length(recordings: Vec<Value>, off: u64, from_link: bool) -> Confidence {
  let s = SongFacts {
    from_link,
    ..song("Cold River", "Harlow Pine", LENGTH + off)
  };
  let all = recordings.into_iter().map(|r| ("Harlow Pine", r)).collect();
  sureness(&knows(all).one(&s, &YEARS))
}

#[test]
fn a_video_may_be_a_little_longer_than_its_song() {
  use Confidence::*;
  let one = || vec![on_album("Cold River", &["Harlow Pine"], LENGTH)];
  for off in [0, 2100, 3500, 4900] {
    assert_eq!(year_of_length(one(), off, true), High, "{off}");
    assert_eq!(
      year_of_length(one(), off, false),
      if off == 0 { High } else { Medium },
      "{off}"
    );
  }
  // The same recording on a single and the album is one lot; another performance is another.
  let single = [
    rel("Single", "Cold River", "1998-01-01"),
    rel("Album", "The Long Field", "1998-03-01"),
  ];
  let mut lot = one();
  lot.push(rec("Cold River", &["Harlow Pine"], LENGTH + 100, &single));
  assert_eq!(year_of_length(lot, 3500, true), High);
  let mut two = one();
  let other = rel("Album", "Other Rooms", "1999-01-01");
  two.push(rec("Cold River", &["Harlow Pine"], LENGTH + 100, &[other]));
  assert_eq!(year_of_length(two, 3500, true), Medium);
  // Nothing else is forgiven: a guest only the answer names.
  let guest = vec![on_album("Cold River", &["Harlow Pine", "Juna Vale"], LENGTH)];
  assert_eq!(year_of_length(guest, 3500, true), Medium);
}

#[test]
fn an_answer_from_before_does_not_hide_the_year_of_a_link() {
  use super::super::run::answer_key;
  let plain = song("Cold River", "Harlow Pine", LENGTH);
  let link = SongFacts {
    from_link: true,
    ..plain.clone()
  };
  for what in ["year", "search"] {
    assert_ne!(answer_key(&plain, what), answer_key(&link, what));
  }
  assert_eq!(answer_key(&plain, "lyrics"), answer_key(&link, "lyrics"));
}

#[test]
fn answers_are_kept_and_temporary_failures_are_not() {
  let s = video("Harlow Pine - Cold River");
  let b = knows(cold_river());
  let now = b.clock.unix();
  let kept = |b: &Bench| b.enricher_cache().kept_at(&s, now);
  assert!(!kept(&b).names && !kept(&b).search);
  let first = b.one(&s, &ALL);
  let asked = b.requests();
  assert_eq!(b.one(&s, &ALL), first);
  assert_eq!(b.requests(), asked, "the second time nothing is asked");
  assert_eq!(b.enricher_cache().known_at(&s, &ALL, now), first);
  assert!(kept(&b).names && kept(&b).search && kept(&b).year);
  // "Not known" is kept too, and so is "right as it is".
  for all in [
    Vec::new(),
    vec![(UPLOADER, on_album("Harlow Pine - Cold River", &[UPLOADER], LENGTH))],
  ] {
    let right = !all.is_empty();
    let b = knows(all);
    let first = b.one(&s, &NAMES);
    let asked = b.requests();
    assert_eq!((b.one(&s, &NAMES), b.requests()), (first, asked));
    assert_eq!(kept(&b).names_right, right);
  }
  // The service is out at the last question: no answer, and none kept.
  let b = Bench::new(|r, _| match r {
    Request::Recordings { artist, .. } if artist == UPLOADER => status(500, ""),
    Request::Recordings { .. } => ok(answer(&[on_album("Cold River", &["Harlow Pine"], LENGTH)])),
    _ => status(404, NOT_FOUND),
  });
  let p = b.run(std::slice::from_ref(&s), &NAMES).0.remove(0);
  assert!(no_names(&p).is_temporary(), "{:?}", p.names);
  assert!(!b.enricher_cache().kept_at(&s, now).names);
}

#[test]
fn a_song_that_got_its_names_keeps_the_rest_of_its_answers() {
  let s = video("Harlow Pine - Cold River");
  let b = knows(cold_river());
  let first = b.one(&s, &ALL);
  let asked = b.requests();
  // The names and the album were written; the year was not.
  let now = SongFacts {
    album: "The Long Field".into(),
    ..s.named(first.names.sure().unwrap())
  };
  b.enricher_cache().carry_over(&s, &now);
  let p = b.one(&now, &ALL);
  assert_eq!((&p.names, &p.year), (&Part::NotAsked, &first.year));
  assert_eq!(b.requests(), asked);
  // Only the album was: the names and the year they go with are still there.
  let now = SongFacts {
    album: "The Long Field".into(),
    ..s.clone()
  };
  b.enricher_cache().carry_over(&s, &now);
  let p = b.one(&now, &ALL);
  assert_eq!((&p.names, &p.year), (&first.names, &first.year));
  assert_eq!(b.requests(), asked);
}

#[test]
fn nothing_is_asked_for_names_without_the_switch_or_the_question() {
  let s = video("Harlow Pine - Cold River");
  let (clock, log) = (Arc::new(TestClock::default()), Log::default());
  let fake = Fake {
    answer: |_: &Request, _| ok(EMPTY),
    clock: clock.clone(),
    log: log.clone(),
  };
  let only_lyrics = Allowed::from_switches(&Switches {
    online_lookups: true,
    musicbrainz: false,
    lrclib: true,
  });
  let e = Enricher::with_parts(only_lyrics.unwrap(), Box::new(fake), clock, Cache::in_memory().unwrap());
  let report = e.run(
    std::slice::from_ref(&s),
    &NAMES,
    &AtomicBool::new(false),
    &mut |_, _| panic!("nothing to say"),
  );
  assert_eq!((report.service_off, log.lock().unwrap().len()), (1, 0));
  // Nobody else is offered: the song needs nothing.
  let b = knows(cold_river());
  let plain = SongFacts { offer: None, ..s };
  let (all, report) = b.run(&[plain], &NAMES);
  assert_eq!((all.len(), report.complete, b.requests()), (0, 1, 0));
}
