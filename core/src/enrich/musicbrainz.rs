//! Reading MusicBrainz' answers and deciding the first release year and the album.
//!
//! Only official releases count. Recordings are told apart by title, artist, version and length;
//! what does not agree is dropped, and when the rest does not settle the year, there is no year.
//! MusicBrainz' own `first-release-date` of a recording is not used: it is wrong now and then (a
//! live recording dated by the studio album), so the dates of the releases are read instead.

use super::text::{self, agree, Agree, Credit, Extra, Kind, Place, Reading, Title};
use super::{Confidence, MbIds, Reason, ReasonCode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Two lengths this close are the same recording.
pub const LENGTH_TOLERANCE_MS: u64 = 5_000;
/// The same for a live, remix or other version, where several recordings have nearly one length.
pub const VERSION_TOLERANCE_MS: u64 = 2_000;
/// Recordings of the same song up to this far off are read too: an older one makes the year unsure.
pub const NEARBY_MS: u64 = 30_000;

/// MusicBrainz' id for "Various Artists".
const VARIOUS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";
const YEARS: std::ops::RangeInclusive<i32> = 1860..=2100;

#[derive(Deserialize)]
pub(crate) struct Search {
  #[serde(default)]
  pub count: u64,
  pub recordings: Vec<Recording>,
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
  aliases: Option<Vec<AliasIn>>,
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

#[derive(Deserialize)]
pub(crate) struct Group {
  #[serde(rename = "first-release-date")]
  first: Option<String>,
}

impl Group {
  pub fn year(&self) -> Option<i32> {
    year_of(self.first.as_deref()?)
  }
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
  /// The one album or single the year rests on: its own first year must agree. `None`: several agree.
  pub check_group: Option<String>,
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
  album: bool,
}

struct Candidate {
  id: String,
  diff: u64,
  agree: Agree,
  /// Its comment says something the app does not know.
  unknown_comment: bool,
  lead_id: String,
  artist_ids: Vec<String>,
  releases: Vec<Release>,
  /// The titles of all its official releases, for matching the song's own album.
  albums: BTreeSet<String>,
}

impl Candidate {
  fn first(&self, tiers: &[Tier]) -> Option<i32> {
    let years = self.releases.iter().filter(|r| tiers.contains(&r.tier)).map(|r| r.year);
    years.min()
  }
}

/// The song as the decision needs it.
pub(crate) struct Wanted<'a> {
  pub reading: &'a Reading,
  pub album: &'a str,
  pub duration_ms: u64,
}

impl Wanted<'_> {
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

/// Decides from every recording MusicBrainz gave for the question.
pub(crate) fn decide(want: &Wanted, recordings: &[Recording]) -> std::result::Result<Found, Reason> {
  let mut other_artist = false;
  let mut other_length = false;
  let (mut near, mut close) = (Vec::new(), Vec::new());
  for r in recordings {
    match candidate(want, r) {
      Ok(c) if c.diff <= want.tolerance() => close.push(c),
      Ok(c) => {
        other_length = true;
        near.push(c);
      }
      Err(Miss::Artist) => other_artist = true,
      Err(Miss::Other) => {}
    }
  }
  if close.is_empty() {
    return Err(if other_length {
      let secs = want.tolerance() / 1000;
      Reason::new(
        ReasonCode::NoMatch,
        format!("MusicBrainz knows the song, but no recording within {secs} seconds of this length."),
      )
    } else if other_artist {
      Reason::new(
        ReasonCode::NoMatch,
        "MusicBrainz knows this title only from other artists.",
      )
    } else {
      Reason::new(ReasonCode::NotKnown, "MusicBrainz does not know this song.")
    });
  }
  let mut sure = want.reading.sure;

  // All artists agree: forget the ones where only the first does.
  if close.iter().any(|c| c.agree == Agree::All) {
    close.retain(|c| c.agree == Agree::All);
    near.retain(|c| c.agree == Agree::All);
  } else {
    sure = false;
  }
  // The song's own album, when it is among the answers, settles what the rest leaves open.
  let album = text::title_key(&text::parse_title(want.album).base);
  let on_album = |c: &Candidate| !album.is_empty() && c.albums.contains(&album);
  if text::is_generic_title(&want.title().base) {
    close.retain(on_album);
    near.clear();
    if close.is_empty() {
      return Err(Reason::new(
        ReasonCode::Ambiguous,
        "Many songs have this title and the album does not tell which one it is.",
      ));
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
    return Err(Reason::new(
      ReasonCode::Ambiguous,
      "Several artists have this name and a song with this title.",
    ));
  }
  let lead = leads.into_iter().next().unwrap_or_default().to_string();
  close.retain(|c| c.lead_id == lead);
  near.retain(|c| c.lead_id == lead);

  let dated = |c: &Candidate| c.first(&[Tier::Own, Tier::Soundtrack]).is_some();
  if close.iter().any(|c| dated(c) && !c.unknown_comment) {
    close.retain(|c| !c.unknown_comment);
    near.retain(|c| !c.unknown_comment);
  } else {
    sure = false;
  }
  if !want.title().is_plain() {
    // Another live recording or remix says nothing about this one.
    near.clear();
    one_version(&mut close, &on_album)?;
  }

  let own = [Tier::Own, Tier::Soundtrack];
  let Some(year) = close.iter().filter_map(|c| c.first(&own)).min() else {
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
      near.iter().filter_map(|c| c.first(&own)).min(),
      "recording of another length",
    ),
  ];
  for (found, what) in older {
    match found {
      Some(y) if y < year - 1 => {
        return Err(Reason::new(
          ReasonCode::Unsure,
          format!("The first album or single is from {year}, but there is a {what} from {y}."),
        ))
      }
      Some(y) if y < year => sure = false,
      _ => {}
    }
  }

  let releases: Vec<(&Candidate, &Release)> = close
    .iter()
    .flat_map(|c| c.releases.iter().map(move |r| (c, r)))
    .filter(|(_, r)| own.contains(&r.tier))
    .collect();
  let groups: BTreeSet<&str> = releases
    .iter()
    .filter(|(_, r)| r.year == year)
    .map(|(_, r)| r.group_id.as_str())
    .collect();
  let check_group = match groups.len() {
    1 if want.title().is_plain() => groups.first().map(|g| g.to_string()).filter(|g| !g.is_empty()),
    _ => None,
  };
  if close.iter().map(|c| c.diff).min().unwrap_or(u64::MAX) > VERSION_TOLERANCE_MS {
    sure = false;
  }
  let Some((best, first)) = releases
    .iter()
    .filter(|(_, r)| r.year == year)
    .min_by_key(|(c, r)| (r.tier, r.date.as_str(), c.diff))
  else {
    return Err(Reason::new(ReasonCode::NoDate, "No official release with a date."));
  };
  let (album, album_group) = album_of(&releases, year);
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
    check_group,
  })
}

/// A live recording or a remix is one certain recording: every match must give the same year, or
/// the song's own album must pick one.
fn one_version(close: &mut Vec<Candidate>, on_album: &dyn Fn(&Candidate) -> bool) -> std::result::Result<(), Reason> {
  let own = [Tier::Own, Tier::Soundtrack];
  let years = |list: &[Candidate]| -> BTreeSet<i32> { list.iter().filter_map(|c| c.first(&own)).collect() };
  if years(close).len() > 1 && close.iter().any(on_album) {
    close.retain(on_album);
  }
  if years(close).len() > 1 {
    return Err(Reason::new(
      ReasonCode::Ambiguous,
      "Several recordings of this version fit and they are from different years.",
    ));
  }
  Ok(())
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
  Other,
}

fn candidate(want: &Wanted, r: &Recording) -> std::result::Result<Candidate, Miss> {
  let Some(length) = r.length.filter(|l| *l > 0.0 && *l < 1e9) else {
    return Err(Miss::Other);
  };
  if r.video == Some(true) || !is_id(&r.id) {
    return Err(Miss::Other);
  }
  let title = text::parse_title(&r.title);
  if title.key() != want.title().key() {
    return Err(Miss::Other);
  }
  let credits = credits(r.artist_credit.as_deref().unwrap_or_default());
  let phrase = phrase(r.artist_credit.as_deref().unwrap_or_default());
  let agreed = agree(
    &want.reading.artist,
    &want.title().feats,
    &credits,
    &phrase,
    &title.feats,
  );
  if agreed == Agree::No {
    return Err(Miss::Artist);
  }

  // What the recording is: its title, its comment, and (for live) the albums it is on.
  let mut kinds = title.kinds.clone();
  let mut words = title.words.clone();
  let comment = r.disambiguation.as_deref().unwrap_or_default().trim();
  let mut unknown_comment = false;
  if !comment.is_empty() {
    match text::classify(comment, Place::Comment) {
      Extra::Version(k, w) => {
        kinds.extend(k);
        words.extend(w);
      }
      Extra::Unknown => unknown_comment = true,
      Extra::Same | Extra::Feat(_) => {}
    }
  }
  let official: Vec<&ReleaseIn> = r
    .releases
    .iter()
    .flatten()
    .filter(|x| x.status.as_deref() == Some("Official"))
    .collect();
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
    return Err(Miss::Other);
  }
  if !same_words(want.title(), &words, &official) {
    return Err(Miss::Other);
  }

  let releases = official.iter().filter_map(|x| release(x, wants)).collect();
  let names = official.iter().flat_map(|x| [x.title.as_deref(), group_title(x)]);
  let albums = names.flatten().map(|t| text::title_key(&text::parse_title(t).base));
  Ok(Candidate {
    id: r.id.clone(),
    diff: (length - want.duration_ms as f64).abs() as u64,
    agree: agreed,
    unknown_comment,
    lead_id: credits.first().map(|c| c.id.clone()).unwrap_or_default(),
    artist_ids: credits.iter().map(|c| c.id.clone()).filter(|id| is_id(id)).collect(),
    releases,
    albums: albums.filter(|k| !k.is_empty()).collect(),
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
  for r in releases {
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
  Some(Release {
    id: r.id.clone().filter(|id| is_id(id)).unwrap_or_default(),
    date: date.to_string(),
    year,
    tier,
    group_id: group.id.clone().filter(|id| is_id(id)).unwrap_or_default(),
    group_title: title,
    album: matches!(primary, "Album" | "EP"),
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

fn credits(list: &[CreditIn]) -> Vec<Credit> {
  let mut featured = false;
  let mut out = Vec::new();
  for c in list {
    let artist = c.artist.as_ref();
    let aliases = artist.and_then(|a| a.aliases.as_deref()).unwrap_or_default();
    // "Search hint" aliases are misspellings and loose words, not names.
    let aliases = aliases.iter().filter(|a| a.kind.as_deref() != Some("Search hint"));
    let names = [c.name.as_deref(), artist.and_then(|a| a.name.as_deref())]
      .into_iter()
      .chain(aliases.map(|a| a.name.as_deref()))
      .flatten()
      .filter(|n| !n.trim().is_empty())
      .map(String::from);
    out.push(Credit {
      names: names.collect(),
      featured,
      id: artist.and_then(|a| a.id.clone()).unwrap_or_default(),
    });
    let join = text::fold(c.joinphrase.as_deref().unwrap_or_default());
    featured |= join.split(' ').any(|w| matches!(w, "feat" | "ft" | "featuring"));
  }
  out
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
