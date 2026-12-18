//! Reading MusicBrainz' answers: which recordings are the song ([`matched`]), and from those the first release year
//! and the album. The genre is decided from the votes of the same recordings (`genre`).
//!
//! Only official releases count. Recordings are told apart by title, artist, version and length;
//! what does not agree is dropped, and when the rest does not settle the year, there is no year.
//! MusicBrainz' own `first-release-date` of a recording is not used: it is wrong now and then (a
//! live recording dated by the studio album), so the dates of the releases are read instead.

use super::genre::{Album, Evidence, VotedIn, Votes};
use super::text::{self, same_guests, Agree, Agreed, Artists, Credit, Extra, Kind, Place, Reading, Title};
use super::{Confidence, MbIds, Reason, ReasonCode, SongFacts};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Two lengths this close are the same recording.
pub const LENGTH_TOLERANCE_MS: u64 = 5_000;
/// The same for a live, remix or other version, where several recordings have nearly one length.
pub const VERSION_TOLERANCE_MS: u64 = 2_000;
/// Recordings of the same song up to this far off are read too: an older one makes the year unsure.
pub const NEARBY_MS: u64 = 30_000;

/// Recordings of one song on unrelated albums this many years apart are not one recording.
const MANY_YEARS: i32 = 7;
/// Most recordings on one page, and most releases of one recording. More is no honest answer.
const MAX_RECORDINGS: usize = 100;
const MAX_RELEASES: usize = 2_000;
/// Most artists of one recording, and most other names read of one artist.
const MAX_NAMES: usize = 50;
/// Albums whose own first year is asked for, for one song.
const MAX_GROUP_CHECKS: usize = 3;

/// MusicBrainz' id for "Various Artists".
const VARIOUS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";
/// The same for [traditional], [anonymous], [unknown], [no artist], [dialogue] and [data].
const STAND_INS: [&str; 6] = [
  "9be7f096-97ec-4615-8957-8d40b5dcbc41",
  "f731ccc4-e22a-43af-a747-64213329e088",
  "125ec42a-7229-4250-afc5-e057484327fe",
  "eec63d3c-3b81-4ad4-b1e4-7c147d4d2b61",
  "314e1c25-dde7-4e4d-b2f4-0a7b9f7c56dc",
  "33cf029c-63b0-41a0-9855-be2a3665fb3b",
];
/// How an artist's comment says that the name is whoever wrote the music, not whoever plays it.
const COMPOSER: [&str; 6] = [
  "composer",
  "composers",
  "compositeur",
  "compositor",
  "compositore",
  "komponist",
];
const YEARS: std::ops::RangeInclusive<i32> = 1860..=2100;

#[derive(Deserialize)]
pub(crate) struct Search {
  #[serde(default)]
  pub count: u64,
  pub recordings: Vec<Recording>,
}

impl Search {
  /// A page of an answer; `None` when it makes no sense or is larger than anything asked for.
  pub fn read(body: &[u8]) -> Option<Search> {
    let page: Search = serde_json::from_slice(body).ok()?;
    let releases = |r: &Recording| r.releases.as_ref().map_or(0, Vec::len);
    let sane = page.recordings.len() <= MAX_RECORDINGS && page.recordings.iter().all(|r| releases(r) <= MAX_RELEASES);
    sane.then_some(page)
  }

  /// What `artist` has to do with the recordings of this title here, in whatever version.
  pub fn share(&self, title: &Title, artist: &Artists) -> Share {
    let of = |r: &Recording| {
      if text::too_long(&r.title) {
        return Share::None;
      }
      let theirs = text::parse_title(&r.title);
      let list = r.artist_credit.as_deref().unwrap_or_default();
      match credits(list) {
        Some(c) if theirs.key() == title.key() => {
          if text::agree(artist, &[], &c, &phrase(list), &[]).level != Agree::No {
            Share::Own
          } else if text::is_credited(artist, &c, &theirs.feats) {
            Share::Named
          } else {
            Share::None
          }
        }
        _ => Share::None,
      }
    };
    self.recordings.iter().map(of).max().unwrap_or_default()
  }
}

/// What an artist has to do with a song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Share {
  #[default]
  None,
  /// On somebody else's recording of it: a guest, or a second name.
  Named,
  /// Has a recording of their own of it.
  Own,
}

#[derive(Deserialize)]
pub(crate) struct Recording {
  id: String,
  title: String,
  length: Option<f64>,
  disambiguation: Option<String>,
  video: Option<bool>,
  #[serde(rename = "artist-credit")]
  artist_credit: Option<Vec<CreditIn>>,
  releases: Option<Vec<ReleaseIn>>,
  tags: Option<Vec<VotedIn>>,
}

#[derive(Deserialize)]
struct CreditIn {
  name: Option<String>,
  joinphrase: Option<String>,
  artist: Option<ArtistIn>,
}

#[derive(Deserialize)]
struct ArtistIn {
  id: Option<String>,
  name: Option<String>,
  disambiguation: Option<String>,
  aliases: Option<Vec<AliasIn>>,
  genres: Option<Vec<VotedIn>>,
}

#[derive(Deserialize)]
struct AliasIn {
  name: Option<String>,
  #[serde(rename = "type")]
  kind: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseIn {
  id: Option<String>,
  title: Option<String>,
  status: Option<String>,
  date: Option<String>,
  #[serde(rename = "artist-credit")]
  artist_credit: Option<Vec<CreditIn>>,
  #[serde(rename = "release-group")]
  group: Option<GroupIn>,
}

#[derive(Deserialize)]
struct GroupIn {
  id: Option<String>,
  title: Option<String>,
  #[serde(rename = "primary-type")]
  primary: Option<String>,
  #[serde(rename = "secondary-types")]
  secondary: Option<Vec<String>>,
}

/// An album or single with its votes and its artists'.
#[derive(Deserialize)]
pub(crate) struct Group {
  #[serde(rename = "first-release-date")]
  first: Option<String>,
  #[serde(rename = "secondary-types")]
  secondary: Option<Vec<String>>,
  genres: Option<Vec<VotedIn>>,
  #[serde(rename = "artist-credit")]
  artist_credit: Option<Vec<CreditIn>>,
}

impl Group {
  /// What is kept of it, and the votes of each of its artists.
  pub fn read(body: &[u8]) -> Option<(Album, Vec<(String, Votes)>)> {
    let g: Group = serde_json::from_slice(body).ok()?;
    let credits = g.artist_credit.as_deref().unwrap_or_default();
    let artists = credits.iter().filter_map(|c| c.artist.as_ref()).take(MAX_NAMES);
    let artists: Vec<(String, Votes)> = artists
      .filter_map(|a| Some((a.id.clone()?, Votes::read(a.genres.as_deref()))))
      .filter(|(id, _)| is_id(id))
      .collect();
    let album = Album {
      year: g.first.as_deref().and_then(year_of),
      soundtrack: g.secondary.iter().flatten().any(|s| s == "Soundtrack"),
      votes: Votes::read(g.genres.as_deref()),
      artists: artists.iter().map(|a| a.0.clone()).collect(),
    };
    Some((album, artists))
  }
}

/// An artist with its votes.
#[derive(Deserialize)]
struct ArtistOut {
  id: String,
  genres: Option<Vec<VotedIn>>,
}

/// The votes of an artist.
pub(crate) fn read_artist(body: &[u8]) -> Option<Votes> {
  let a: ArtistOut = serde_json::from_slice(body).ok()?;
  is_id(&a.id).then(|| Votes::read(a.genres.as_deref()))
}

/// The year a date or year text starts with ("1975-11-21", "1975"); `None` when there is none.
pub fn year_of(text: &str) -> Option<i32> {
  let t = text.trim();
  let year = t.get(..4)?;
  if !year.bytes().all(|b| b.is_ascii_digit()) || t.as_bytes().get(4).is_some_and(u8::is_ascii_digit) {
    return None;
  }
  year.parse().ok().filter(|y| YEARS.contains(y))
}

/// What MusicBrainz has for one song. Either part can be missing on its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Found {
  pub year: i32,
  pub confidence: Confidence,
  pub why: String,
  pub album: std::result::Result<String, Reason>,
  pub ids: MbIds,
  /// The albums the year rests on (or the one single): their own first year must agree.
  pub check_groups: Vec<String>,
}

/// How a release counts for the year.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
  /// An album, single or EP of the artist (or, for a version, of its own kind).
  Own,
  Soundtrack,
  /// A compilation, a various-artists release or one of no known kind.
  Other,
}

struct Release {
  id: String,
  date: String,
  year: i32,
  tier: Tier,
  group_id: String,
  group_title: String,
  /// See [`text::album_key`].
  group_key: String,
  /// An album or EP; else a single or something else.
  album: bool,
  /// By various artists: its votes are not about the song.
  various: bool,
}

/// One recording that may be the song, reduced to what the decision needs.
struct Candidate {
  id: String,
  diff: u64,
  agreed: Agreed,
  /// Its comment says something the app does not know.
  unknown_comment: bool,
  composer: bool,
  remaster: bool,
  lead_id: String,
  artist_ids: Vec<String>,
  votes: Votes,
  /// The earliest release of each album or single.
  releases: Vec<Release>,
  /// The song's own album is among its official releases.
  on_album: bool,
  /// The same, as an album of the artist and not as a compilation.
  on_own_album: bool,
}

impl Candidate {
  fn first(&self, tiers: &[Tier]) -> Option<i32> {
    let years = self.releases.iter().filter(|r| tiers.contains(&r.tier)).map(|r| r.year);
    years.min()
  }

  fn own(&self) -> impl Iterator<Item = &Release> {
    self.releases.iter().filter(|r| OWN.contains(&r.tier))
  }
}

/// The releases that can give a year.
const OWN: [Tier; 2] = [Tier::Own, Tier::Soundtrack];

/// The song as the decision needs it.
pub(crate) struct Wanted<'a> {
  pub reading: &'a Reading,
  pub duration_ms: u64,
  /// The song's own album; see [`text::album_key`].
  album: String,
  /// The length is a video's: a few seconds of silence around the song say nothing against a recording.
  from_link: bool,
}

impl<'a> Wanted<'a> {
  pub fn new(reading: &'a Reading, song: &SongFacts) -> Wanted<'a> {
    Wanted {
      reading,
      duration_ms: song.duration_ms,
      album: text::album_key(&song.album),
      from_link: song.from_link,
    }
  }

  fn title(&self) -> &Title {
    &self.reading.title
  }

  pub fn tolerance(&self) -> u64 {
    if self.title().is_plain() {
      LENGTH_TOLERANCE_MS
    } else {
      VERSION_TOLERANCE_MS
    }
  }

  /// How far off recordings are asked for.
  pub fn window(&self) -> u64 {
    if self.title().is_plain() {
      NEARBY_MS
    } else {
      VERSION_TOLERANCE_MS
    }
  }
}

/// The answer so far, page by page. A page is reduced before the next one is asked for.
#[derive(Default)]
pub(crate) struct Pile {
  /// Recordings read.
  pub seen: u64,
  close: Vec<Candidate>,
  near: Vec<Candidate>,
  other_artist: bool,
  without_guest: bool,
  /// The song is on its own album as another version.
  other_version_on_album: bool,
}

impl Pile {
  pub fn add(&mut self, want: &Wanted, page: &Search) {
    self.seen += page.recordings.len() as u64;
    for r in &page.recordings {
      match candidate(want, r) {
        Ok(c) if c.diff <= want.tolerance() => self.close.push(c),
        Ok(c) => self.near.push(c),
        Err(Miss::Artist) => self.other_artist = true,
        Err(Miss::Guest) => self.without_guest = true,
        Err(Miss::Version { on_album }) => self.other_version_on_album |= on_album,
        Err(Miss::Other) => {}
      }
    }
  }

  /// Why nothing is close.
  fn nothing(&self, want: &Wanted) -> Reason {
    let (code, text) = if !self.near.is_empty() {
      let secs = want.tolerance() / 1000;
      let text = format!("MusicBrainz knows the song, but no recording within {secs} seconds of this length.");
      (ReasonCode::NoMatch, text)
    } else if self.without_guest {
      let text = "MusicBrainz knows the song, but not with everyone named here.";
      (ReasonCode::NoMatch, text.to_string())
    } else if self.other_artist {
      let text = "MusicBrainz knows this title only from other artists.";
      (ReasonCode::NoMatch, text.to_string())
    } else {
      (ReasonCode::NotKnown, "MusicBrainz does not know this song.".to_string())
    };
    Reason::new(code, text)
  }
}

fn ambiguous<T>(text: &str) -> std::result::Result<T, Reason> {
  Err(Reason::new(ReasonCode::Ambiguous, text))
}

/// The recordings that are the song.
pub(crate) struct Matched {
  /// On the song's own album, when that is among the answers.
  close: Vec<Candidate>,
  /// The rest, on other albums.
  elsewhere: Vec<Candidate>,
  /// The song of another length.
  near: Vec<Candidate>,
  /// Title, artist, guests and album agree exactly.
  sure: bool,
  /// `sure`, whatever the album.
  same: bool,
  own_album: bool,
  /// The artist is a composer: the recording could be anyone's.
  composer: bool,
}

/// Picks the recordings that are the song out of everything MusicBrainz gave for the question.
pub(crate) fn matched(want: &Wanted, mut pile: Pile) -> std::result::Result<Matched, Reason> {
  if pile.close.is_empty() {
    return Err(pile.nothing(want));
  }
  let (mut close, mut near) = (std::mem::take(&mut pile.close), std::mem::take(&mut pile.near));
  let mut sure = want.reading.sure;
  // The artist tag turns up as a guest: it names one, not an uploader.
  if close.iter().any(|c| c.agreed.tagged) {
    close.retain(|c| c.agreed.tagged);
    near.retain(|c| c.agreed.tagged);
  }
  // Everyone is accounted for: forget the recordings that name more people.
  if close.iter().any(|c| c.agreed.level == Agree::All) {
    close.retain(|c| c.agreed.level == Agree::All);
    near.retain(|c| c.agreed.level == Agree::All);
  } else {
    sure = false;
    if !close
      .iter()
      .all(|c| same_guests(&c.agreed.guests, &close[0].agreed.guests))
    {
      return ambiguous("Versions with different guests fit, and the song does not say which one it is.");
    }
  }
  // The song's own album, when it is among the answers, settles what the rest leaves open.
  let on_album = |c: &Candidate| c.on_album;
  if text::is_generic_title(&want.title().base) {
    close.retain(on_album);
    near.clear();
    if close.is_empty() {
      return ambiguous("Many songs have this title and the album does not tell which one it is.");
    }
  }
  let mut leads: BTreeSet<&str> = close.iter().map(|c| c.lead_id.as_str()).collect();
  if leads.len() > 1 {
    leads = close
      .iter()
      .filter(|c| on_album(c))
      .map(|c| c.lead_id.as_str())
      .collect();
  }
  if leads.len() != 1 {
    return ambiguous("Several artists have this name and a song with this title.");
  }
  let lead = leads.into_iter().next().unwrap_or_default().to_string();
  close.retain(|c| c.lead_id == lead);
  near.retain(|c| c.lead_id == lead);

  let live = want.title().kinds.contains(&Kind::Live);
  if live {
    live_proof(want, &mut close)?;
    sure &= want.reading.names_concert();
  }
  let composer = close.iter().any(|c| c.composer);
  let same = sure;
  let own_album = close.iter().any(|c| c.on_own_album);
  let here = |c: &Candidate| if own_album { c.on_own_album } else { c.on_album };
  let mut elsewhere = Vec::new();
  if close.iter().any(here) {
    (close, elsewhere) = close.into_iter().partition(here);
  } else if !want.album.is_empty() {
    if pile.other_version_on_album {
      let text = "On this album the song is another version.";
      return Err(Reason::new(ReasonCode::NoMatch, text));
    }
    sure = false;
  }
  Ok(Matched {
    close,
    elsewhere,
    near,
    sure,
    same,
    own_album,
    composer,
  })
}

impl Matched {
  /// What the votes say of the song, and the album to ask about: its own, else the first.
  pub fn evidence(&self, want: &Wanted) -> Evidence {
    let all = || self.close.iter().chain(&self.elsewhere);
    let known = |c: &&Candidate| !c.unknown_comment;
    let clear = all().any(|c| known(&c));
    let mut votes = Votes::default();
    for c in all().filter(|c| !clear || known(c)) {
      votes.add(&c.votes);
    }
    let kinds = &want.title().kinds;
    let restyled = |k: &Kind| {
      matches!(
        k,
        Kind::Remix | Kind::DjMix | Kind::Cover | Kind::Orchestral | Kind::Speed
      )
    };
    Evidence {
      votes,
      plain: want.title().is_plain(),
      restyled: kinds.iter().any(restyled),
      sure: self.same && clear,
      composer: self.composer,
      artist: self
        .close
        .first()
        .map(|c| c.lead_id.clone())
        .filter(|id| is_id(id))
        .unwrap_or_default(),
      album: self.album(want),
    }
  }

  fn album(&self, want: &Wanted) -> Option<String> {
    let all = || self.close.iter().chain(&self.elsewhere);
    let of_artist = || {
      let own = all().flat_map(Candidate::own);
      own.filter(|r| !r.group_id.is_empty() && !r.various)
    };
    let named = of_artist().filter(|r| !want.album.is_empty() && r.group_key == want.album);
    let first = |list: Vec<&Release>| {
      let best = list
        .into_iter()
        .min_by_key(|r| (!r.album, r.tier, r.date.clone(), r.group_id.clone()));
      best.map(|r| r.group_id.clone())
    };
    first(named.collect()).or_else(|| first(of_artist().collect()))
  }
}

/// Decides the year and the album from the recordings that are the song.
pub(crate) fn decide(want: &Wanted, found: Matched) -> std::result::Result<Found, Reason> {
  let Matched {
    mut close,
    mut elsewhere,
    mut near,
    mut sure,
    own_album,
    composer,
    ..
  } = found;
  if composer {
    return ambiguous("The artist is a composer, so the recording could be anyone's.");
  }
  let plain = want.title().is_plain();
  let dated = |c: &Candidate| c.first(&OWN).is_some();
  if close.iter().any(|c| dated(c) && !c.unknown_comment) {
    close.retain(|c| !c.unknown_comment);
    near.retain(|c| !c.unknown_comment);
  } else {
    sure = false;
  }
  elsewhere.retain(|c| !c.unknown_comment);
  let apart = first_years(&close);
  let one_lot = first_years(close.iter().chain(&elsewhere)).len() == 1;
  if !plain {
    // Another live recording or remix says nothing about this one.
    near.clear();
    elsewhere.clear();
    let years: BTreeSet<i32> = close.iter().filter_map(|c| c.first(&OWN)).collect();
    if years.len() > 1 {
      return ambiguous("Several recordings of this version fit and they are from different years.");
    }
  }
  let (oldest, newest) = (apart.iter().min(), apart.iter().max());
  if oldest.zip(newest).is_some_and(|(a, b)| b - a > MANY_YEARS) {
    return ambiguous("Recordings many years apart fit, and no album tells which one it is.");
  }

  let Some(year) = close.iter().filter_map(|c| c.first(&OWN)).min() else {
    let any = close.iter().any(|c| c.first(&[Tier::Other]).is_some());
    return Err(if any {
      Reason::new(
        ReasonCode::OnlyCompilations,
        "Only compilations are known, and their year is not the song's.",
      )
    } else {
      Reason::new(
        ReasonCode::NoDate,
        "MusicBrainz knows the song, but no official release with a date.",
      )
    });
  };
  // An older compilation, or an older recording of nearly this length, proves the year too late.
  let older = [
    (
      close.iter().filter_map(|c| c.first(&[Tier::Other])).min(),
      "compilation",
    ),
    (
      near.iter().filter_map(|c| c.first(&OWN)).min(),
      "recording of another length",
    ),
    (
      older_elsewhere(want, &close, &elsewhere, year, own_album),
      "release of the song",
    ),
  ];
  for (found, what) in older {
    if let Some(y) = found.filter(|y| *y < year) {
      return Err(Reason::new(
        ReasonCode::Unsure,
        format!("The first album or single is from {year}, but there is a {what} from {y}."),
      ));
    }
  }
  sure &= elsewhere.iter().all(|c| c.first(&OWN).is_none_or(|y| y >= year));

  let releases: Vec<(&Candidate, &Release)> = close.iter().flat_map(|c| c.own().map(move |r| (c, r))).collect();
  let off = close.iter().map(|c| c.diff).min().unwrap_or(u64::MAX);
  // A video often has a little silence more than the song. With only one lot of recordings that fit, it is that one.
  if off > VERSION_TOLERANCE_MS && !(want.from_link && plain && one_lot) {
    sure = false;
  }
  let Some((best, first)) = releases
    .iter()
    .filter(|(_, r)| r.year == year)
    .min_by_key(|(c, r)| (r.tier, r.date.as_str(), c.diff))
  else {
    return Err(Reason::new(ReasonCode::NoDate, "No official release with a date."));
  };
  let (album, album_group) = if !plain && apart.len() > 1 {
    (ambiguous("Several recordings of this version fit."), None)
  } else {
    album_of(&releases, year)
  };
  Ok(Found {
    year,
    confidence: if sure { Confidence::High } else { Confidence::Medium },
    why: format!("First released on \"{}\" in {year}.", first.group_title),
    album,
    ids: MbIds {
      recording: best.id.clone(),
      artists: best.artist_ids.clone(),
      release: first.id.clone(),
      release_group: album_group.unwrap_or_else(|| first.group_id.clone()),
    },
    check_groups: check_groups(&releases, year),
  })
}

/// A live song needs more than its length: its own album, or a place or date that agrees (which
/// `same_words` has compared already). Every concert has the song in about this length.
fn live_proof(want: &Wanted, close: &mut Vec<Candidate>) -> std::result::Result<(), Reason> {
  if want.album.is_empty() {
    return match want.reading.names_concert() {
      true => Ok(()),
      false => ambiguous("A live recording, and nothing says which concert it is from."),
    };
  }
  close.retain(|c| c.on_album);
  if close.is_empty() {
    let text = "MusicBrainz has no live recording of the song from this album.";
    return Err(Reason::new(ReasonCode::NoMatch, text));
  }
  Ok(())
}

/// The first year of each lot of recordings that share an album, single or soundtrack. Recordings
/// of one song that share none may be different performances.
fn first_years<'a>(close: impl IntoIterator<Item = &'a Candidate>) -> Vec<i32> {
  let mut lots: Vec<(BTreeSet<&str>, i32)> = Vec::new();
  for c in close {
    let Some(mut year) = c.first(&OWN) else { continue };
    let ids = c.own().flat_map(|r| [r.group_id.as_str(), r.group_key.as_str()]);
    let mut names: BTreeSet<&str> = ids.filter(|s| !s.is_empty()).collect();
    lots.retain(|lot| {
      let apart = lot.0.is_disjoint(&names);
      if !apart {
        names.extend(&lot.0);
        year = year.min(lot.1);
      }
      apart
    });
    lots.push((names, year));
  }
  lots.into_iter().map(|lot| lot.1).collect()
}

/// The year of an older recording that is not on the song's own album, when it speaks against the
/// album's year: shortly before it or a single (the song came out first on that), or when the
/// album's recording is a remaster, or is known from that album only as a compilation. An old
/// recording on some other album is another performance.
fn older_elsewhere(
  want: &Wanted,
  close: &[Candidate],
  elsewhere: &[Candidate],
  year: i32,
  own_album: bool,
) -> Option<i32> {
  let any = !own_album || want.title().remaster || close.iter().any(|c| c.remaster);
  let releases = elsewhere.iter().flat_map(|c| &c.releases);
  let older = releases.filter(|r| r.year < year && (any || !r.album || year - r.year <= 2));
  older.map(|r| r.year).min()
}

/// The albums behind the year, whose own first year must agree; a single when it stands alone.
fn check_groups(releases: &[(&Candidate, &Release)], year: i32) -> Vec<String> {
  let mut winners: Vec<&Release> = releases.iter().map(|r| r.1).filter(|r| r.year == year).collect();
  winners.sort_by_key(|r| (r.tier, r.date.as_str()));
  if winners.iter().any(|r| r.album) {
    winners.retain(|r| r.album);
  } else if winners.iter().any(|r| r.group_id != winners[0].group_id) {
    winners.clear();
  }
  let mut ids: Vec<String> = Vec::new();
  for r in winners {
    if !r.group_id.is_empty() && !ids.contains(&r.group_id) && ids.len() < MAX_GROUP_CHECKS {
      ids.push(r.group_id.clone());
    }
  }
  ids
}

/// The earliest album the song is on, when there is exactly one.
fn album_of(releases: &[(&Candidate, &Release)], year: i32) -> (std::result::Result<String, Reason>, Option<String>) {
  let mut first: BTreeMap<&str, (&str, &str, Tier)> = BTreeMap::new();
  for (_, r) in releases.iter().filter(|(_, r)| r.album && !r.group_id.is_empty()) {
    let known = first.entry(&r.group_id).or_insert((&r.date, &r.group_title, r.tier));
    if r.date.as_str() < known.0 {
      known.0 = &r.date;
    }
  }
  if first.values().any(|a| a.2 == Tier::Own) {
    first.retain(|_, a| a.2 == Tier::Own);
  }
  let none = |code, text: &str| (Err(Reason::new(code, text)), None);
  let Some((id, best)) = first.iter().min_by_key(|(_, a)| a.0) else {
    return none(ReasonCode::SingleOnly, "The song is known only as a single.");
  };
  // "1976" and "1976-12-08" cannot be put in order; two names at one date cannot be chosen between.
  let rival = first.iter().any(|(other, a)| {
    let len = a.0.len().min(best.0.len());
    let same_date = a.0.as_bytes()[..len] == best.0.as_bytes()[..len];
    other != id && text::title_key(a.1) != text::title_key(best.1) && same_date
  });
  if rival {
    return none(ReasonCode::Ambiguous, "The song came out on several albums at once.");
  }
  if year_of(best.0).is_none_or(|y| y > year + 2) {
    return none(
      ReasonCode::Unsure,
      "The first album with the song came out years after it.",
    );
  }
  (Ok(best.1.to_string()), Some(id.to_string()))
}

enum Miss {
  Artist,
  /// The artist's, but without a guest our side names.
  Guest,
  /// The song, but another version of it.
  Version {
    on_album: bool,
  },
  Other,
}

fn candidate(want: &Wanted, r: &Recording) -> std::result::Result<Candidate, Miss> {
  let Some(length) = r.length.filter(|l| *l > 0.0 && *l < 1e9) else {
    return Err(Miss::Other);
  };
  if r.video == Some(true) || !is_id(&r.id) {
    return Err(Miss::Other);
  }
  let comment = r.disambiguation.as_deref().unwrap_or_default().trim();
  if text::too_long(&r.title) || text::too_long(comment) {
    return Err(Miss::Other);
  }
  let title = text::parse_title(&r.title);
  if title.key() != want.title().key() {
    return Err(Miss::Other);
  }
  let list = r.artist_credit.as_deref().unwrap_or_default();
  let Some(credits) = credits(list) else {
    return Err(Miss::Artist);
  };
  let said = text::classify(comment, Place::Comment);
  let mut also = title.feats.clone();
  if let Extra::Feat(names) = &said {
    also.extend(names.iter().cloned());
  }
  let agreed = want.reading.agree(&credits, &phrase(list), &also);
  match agreed.level {
    Agree::No => return Err(Miss::Artist),
    Agree::Missing => return Err(Miss::Guest),
    Agree::Extra | Agree::All => {}
  }
  let official: Vec<&ReleaseIn> = r
    .releases
    .iter()
    .flatten()
    .filter(|x| x.status.as_deref() == Some("Official"))
    .collect();
  let named_so = |x: &ReleaseIn| {
    let names = [x.title.as_deref(), group_title(x)];
    !want.album.is_empty() && names.into_iter().flatten().any(|t| text::album_key(t) == want.album)
  };
  let on_album = official.iter().any(|x| named_so(x));

  // What the recording is: its title, its comment, and (for live) the albums it is on.
  let mut kinds = title.kinds.clone();
  let mut words = title.words.clone();
  let mut unknown_comment = false;
  match said {
    Extra::Version(k, w) => {
      kinds.extend(k);
      words.extend(w);
    }
    Extra::Unknown => unknown_comment = true,
    Extra::Same | Extra::Feat(_) => {}
  }
  let wants = &want.title().kinds;
  // Nothing but live albums (compilations aside): a live recording, also when nothing says so. A
  // studio recording that is also on a live album stays what it is.
  let is = |x: &ReleaseIn, kind: &str| secondary(x).iter().any(|s| s == kind);
  let on_live =
    official.iter().any(|x| is(x, "Live")) && official.iter().all(|x| is(x, "Live") || is(x, "Compilation"));
  if wants.contains(&Kind::Live) && on_live {
    kinds.insert(Kind::Live);
  }
  if &kinds != wants || kinds.contains(&Kind::DjMix) {
    return Err(Miss::Version { on_album });
  }
  if !same_words(want.title(), &words, &official) {
    return Err(Miss::Version { on_album });
  }

  let mut first: BTreeMap<(String, Tier), Release> = BTreeMap::new();
  let mut on_own_album = false;
  for x in &official {
    let Some(new) = release(x, wants) else { continue };
    on_own_album |= OWN.contains(&new.tier) && named_so(x);
    let name = if new.group_id.is_empty() {
      &new.group_title
    } else {
      &new.group_id
    };
    let id = (name.clone(), new.tier);
    if first.get(&id).is_none_or(|known| new.date < known.date) {
      first.insert(id, new);
    }
  }
  Ok(Candidate {
    id: r.id.clone(),
    diff: (length - want.duration_ms as f64).abs() as u64,
    agreed,
    unknown_comment,
    composer: credits.iter().any(|c| c.composer && !c.featured),
    remaster: title.remaster || text::says_remaster(comment),
    lead_id: credits.first().map(|c| c.id.clone()).unwrap_or_default(),
    artist_ids: credits.iter().map(|c| c.id.clone()).filter(|id| is_id(id)).collect(),
    votes: Votes::read(r.tags.as_deref()),
    releases: first.into_values().collect(),
    on_album,
    on_own_album,
  })
}

/// The words that name the version must be the same ("Todd Terry" is not "Todd Terry club"). A live
/// recording may say more than the song does ("Live" fits "Live at Wembley"), never something else.
fn same_words(ours: &Title, theirs: &BTreeSet<String>, releases: &[&ReleaseIn]) -> bool {
  if ours.is_plain() {
    return true;
  }
  if ours.kinds.contains(&Kind::Remix) || !ours.kinds.contains(&Kind::Live) {
    return &ours.words == theirs;
  }
  let mut said = theirs.clone();
  // The name of a live album says where it was; the name of any other album does not.
  let is_live = |r: &&&ReleaseIn| secondary(r).iter().any(|s| s == "Live");
  for r in releases.iter().filter(is_live) {
    let folded = text::fold(r.title.as_deref().unwrap_or_default());
    said.extend(folded.split(' ').map(String::from));
  }
  ours.words.is_subset(&said)
}

fn secondary(r: &ReleaseIn) -> &[String] {
  let group = r.group.as_ref();
  group.and_then(|g| g.secondary.as_deref()).unwrap_or_default()
}

fn group_title(r: &ReleaseIn) -> Option<&str> {
  r.group.as_ref()?.title.as_deref()
}

fn release(r: &ReleaseIn, kinds: &BTreeSet<Kind>) -> Option<Release> {
  let date = r.date.as_deref().unwrap_or_default().trim();
  let year = year_of(date)?;
  let group = r.group.as_ref()?;
  let primary = group.primary.as_deref().unwrap_or_default();
  let various = r.artist_credit.iter().flatten().any(|c| {
    let a = c.artist.as_ref();
    a.and_then(|a| a.id.as_deref()) == Some(VARIOUS) || c.name.as_deref() == Some("Various Artists")
  });
  // A live, remix, DJ mix, demo or spoken release says nothing about the song itself.
  let fits = |s: &String| match s.as_str() {
    "Live" => kinds.contains(&Kind::Live),
    "Remix" => kinds.contains(&Kind::Remix),
    "Demo" => kinds.contains(&Kind::Demo),
    s => matches!(s, "Mixtape/Street" | "Soundtrack" | "Compilation"),
  };
  if !secondary(r).iter().all(fits) {
    return None;
  }
  let is = |kind: &str| secondary(r).iter().any(|s| s == kind);
  let tier = if !matches!(primary, "Album" | "Single" | "EP") || is("Compilation") {
    Tier::Other
  } else if is("Soundtrack") {
    Tier::Soundtrack
  } else if various {
    Tier::Other
  } else {
    Tier::Own
  };
  let title = text_line(group.title.as_deref().or(r.title.as_deref()).unwrap_or_default())?;
  let group_key = text::album_key(&title);
  Some(Release {
    id: r.id.clone().filter(|id| is_id(id)).unwrap_or_default(),
    date: date.to_string(),
    year,
    tier,
    group_id: group.id.clone().filter(|id| is_id(id)).unwrap_or_default(),
    group_title: title,
    group_key,
    album: matches!(primary, "Album" | "EP"),
    various,
  })
}

/// One line of sane length without control characters; `None` otherwise.
fn text_line(s: &str) -> Option<String> {
  let s = s.trim();
  let ok = !s.is_empty() && s.chars().count() <= 300 && !s.chars().any(char::is_control);
  ok.then(|| s.to_string())
}

/// A MusicBrainz id: a UUID in lower case.
fn is_id(s: &str) -> bool {
  let shape = |(i, b): (usize, u8)| match i {
    8 | 13 | 18 | 23 => b == b'-',
    _ => b.is_ascii_hexdigit(),
  };
  s.len() == 36 && s.bytes().enumerate().all(shape)
}

/// The credited artists; `None` when nobody in particular is credited, or more than anyone reads.
fn credits(list: &[CreditIn]) -> Option<Vec<Credit>> {
  if list.len() > MAX_NAMES {
    return None;
  }
  let mut featured = false;
  let mut out = Vec::new();
  for c in list {
    let artist = c.artist.as_ref();
    let own = [c.name.as_deref(), artist.and_then(|a| a.name.as_deref())];
    let id = artist.and_then(|a| a.id.clone()).unwrap_or_default();
    let nobody = own.iter().flatten().any(|n| text::is_stand_in(n));
    if !featured && (nobody || id == VARIOUS || STAND_INS.contains(&id.as_str())) {
      return None;
    }
    let aliases = artist.and_then(|a| a.aliases.as_deref()).unwrap_or_default();
    // "Search hint" aliases are misspellings and loose words, not names.
    let aliases = aliases.iter().filter(|a| a.kind.as_deref() != Some("Search hint"));
    let aliases = aliases.take(MAX_NAMES).map(|a| a.name.as_deref());
    let names: Vec<&str> = own.into_iter().chain(aliases).flatten().collect();
    let join = c.joinphrase.as_deref().unwrap_or_default();
    if names.iter().any(|n| text::too_long(n)) || text::too_long(join) {
      return None;
    }
    let names = names.into_iter().filter(|n| !n.trim().is_empty());
    let says = artist.and_then(|a| a.disambiguation.as_deref()).unwrap_or_default();
    let says: String = text::fold(&says.chars().take(text::MAX_TEXT).collect::<String>());
    out.push(Credit {
      names: names.map(String::from).collect(),
      featured,
      id,
      composer: says.split(' ').any(|w| COMPOSER.contains(&w)),
    });
    featured |= text::fold(join)
      .split(' ')
      .any(|w| matches!(w, "feat" | "ft" | "featuring"));
  }
  Some(out)
}

fn phrase(list: &[CreditIn]) -> String {
  let part = |c: &CreditIn| {
    format!(
      "{}{}",
      c.name.as_deref().unwrap_or_default(),
      c.joinphrase.as_deref().unwrap_or_default()
    )
  };
  list.iter().map(part).collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn years() {
    assert_eq!(year_of("1975-11-21"), Some(1975));
    assert_eq!(year_of(" 1975 "), Some(1975));
    for bad in [
      "",
      "75",
      "0000",
      "19755",
      "????-11",
      "1500",
      "\u{661}\u{669}\u{667}\u{665}",
    ] {
      assert_eq!(year_of(bad), None, "{bad}");
    }
  }

  #[test]
  fn ids() {
    assert!(is_id("6b47c9a0-b9e1-3df9-a5e8-50a6ce0dbdbd"));
    for bad in [
      "",
      "../../secret",
      "6b47c9a0-b9e1-3df9-a5e8-50a6ce0dbdb",
      "6b47c9a0xb9e1x3df9xa5e8x50a6ce0dbdbd",
    ] {
      assert!(!is_id(bad));
    }
  }
}
