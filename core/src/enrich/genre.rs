//! One broad genre for a song, from the votes MusicBrainz' users gave the song, its album and its artist.
//!
//! Only the votes are kept in the cache, never the result, so a change of the genre table or of the rules
//! below needs no request. A song whose votes do not settle it gets no genre: a wrong one is worse.

use super::{Confidence, Reason, ReasonCode};
use crate::genres::{genre_key, official_genre, BROAD_GENRES};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Names counted for one song, album or artist. More is no honest answer; the rest is left out.
const MAX_VOTED: usize = 200;
/// The longest name of a genre.
const MAX_NAME: usize = 80;

const ROCK: &str = "Rock";
const ELECTRONIC: &str = "Electronic";
const REGGAE: &str = "Reggae";
const FILM: &str = "Film & Game Music";

/// Votes of a song, its album or its artist from which on they say something.
const ENOUGH: u64 = 4;

/// Words that also stand for what they are the family of: a vote for "rock" may mean metal. Each is also
/// the broad genre of its family.
const FAMILIES: [(&str, &str, &[&str]); 3] = [
  ("rock", ROCK, &["Metal", "Punk", "Indie & Alternative"]),
  (
    "electronic",
    ELECTRONIC,
    &["Ambient", "House & Techno", "Drum & Bass and Dubstep"],
  ),
  ("reggae", REGGAE, &["Dub"]),
];

/// A genre as MusicBrainz lists it, with its votes.
#[derive(Deserialize)]
pub(crate) struct VotedIn {
  name: Option<String>,
  count: Option<i64>,
}

/// How many votes each name got. Moods and other tags are in it too; [`Tally`] leaves them out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Votes(BTreeMap<String, u32>);

impl Votes {
  pub fn read(list: Option<&[VotedIn]>) -> Votes {
    let mut votes = Votes::default();
    for v in list.unwrap_or_default().iter().take(MAX_VOTED) {
      let name = v.name.as_deref().unwrap_or_default().trim();
      let count = u32::try_from(v.count.unwrap_or_default()).unwrap_or_default();
      if count > 0 && !name.is_empty() && name.chars().count() <= MAX_NAME {
        votes.give(name, count);
      }
    }
    votes
  }

  fn give(&mut self, name: &str, count: u32) {
    let votes = self.0.entry(name.to_lowercase()).or_default();
    *votes = votes.saturating_add(count);
  }

  pub fn add(&mut self, more: &Votes) {
    for (name, count) in &more.0 {
      self.give(name, *count);
    }
  }

  pub fn is_empty(&self) -> bool {
    self.0.is_empty()
  }
}

/// What the recordings that are the song say, and where to ask for the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Evidence {
  /// The votes of every recording that is the song.
  pub votes: Votes,
  /// The song itself, no live or other version.
  pub plain: bool,
  /// A version that may be of another genre than the song: a remix of a pop song can be techno.
  pub restyled: bool,
  /// Title, artist and guests agree exactly.
  pub sure: bool,
  /// The artist is a composer, so others may play the song.
  pub composer: bool,
  /// The first artist's id.
  pub artist: String,
  /// The id of the album (or single) the song is on.
  pub album: Option<String>,
}

/// What MusicBrainz says about an album or single.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Album {
  pub year: Option<i32>,
  pub soundtrack: bool,
  pub votes: Votes,
  /// The ids of the artists it is by.
  pub artists: Vec<String>,
}

/// A genre for one song.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
  pub genre: &'static str,
  pub confidence: Confidence,
  pub why: String,
}

/// Votes put under the broad genres. Only official genre names count, spelled as MusicBrainz spells them: one person
/// may vote for "hip hop", "hip-hop" and "hiphop".
#[derive(Default)]
struct Tally {
  broad: BTreeMap<&'static str, u64>,
  /// The names behind each broad genre.
  names: BTreeMap<&'static str, Vec<(&'static str, u64)>>,
  /// A family's word that counts for one of its children, and its votes.
  moved: BTreeMap<&'static str, (&'static str, u64)>,
  /// Real genres without a broad one ("instrumental") were named.
  outside: bool,
}

impl Tally {
  fn of(votes: &Votes) -> Tally {
    let mut t = Tally::default();
    // A family's own word, kept apart until the rest is counted.
    let mut words: Vec<(usize, u64)> = Vec::new();
    for (name, count) in &votes.0 {
      let count = u64::from(*count);
      let Some(g) = official_genre(name) else {
        continue;
      };
      let Some(broad) = g.broad else {
        t.outside = true;
        continue;
      };
      if let Some(family) = FAMILIES.iter().position(|f| f.0 == g.name) {
        words.push((family, count));
        continue;
      }
      *t.broad.entry(broad).or_default() += count;
      t.names.entry(broad).or_default().push((g.name, count));
    }
    for (family, count) in words {
      let (word, parent, children) = FAMILIES[family];
      let has = |b: &str| t.broad.get(b).copied().unwrap_or_default();
      let child = children.iter().copied().max_by_key(|c| has(c)).unwrap_or(parent);
      // To the strongest child, when it has as many votes as the family's other names and half the word's. Reggae
      // artists have dub versions, so there it needs more than the word.
      let enough = match parent {
        REGGAE => has(child) > count,
        _ => has(child) * 2 >= count,
      };
      let to = if enough && has(child) >= has(parent).max(1) {
        t.moved.insert(child, (word, count));
        child
      } else {
        parent
      };
      *t.broad.entry(to).or_default() += count;
    }
    t
  }

  fn total(&self) -> u64 {
    self.broad.values().sum()
  }

  fn votes(&self, broad: &str) -> u64 {
    self.broad.get(broad).copied().unwrap_or_default()
  }

  /// At least `percent` of all votes are for `broad`.
  fn share(&self, broad: &str, percent: u64) -> bool {
    self.total() > 0 && self.votes(broad) * 100 >= self.total() * percent
  }

  /// The broad genre with the most votes; a tie has none.
  fn winner(&self) -> Option<&'static str> {
    let most = self.broad.values().max()?;
    let mut best = self.broad.iter().filter(|(_, n)| *n == most);
    let (name, _) = best.next()?;
    best.next().is_none().then_some(*name)
  }

  /// How many votes the second has.
  fn second(&self, winner: &str) -> u64 {
    let others = self.broad.iter().filter(|(b, _)| **b != winner);
    others.map(|(_, n)| *n).max().unwrap_or_default()
  }

  /// "12 of 14 votes on MusicBrainz (classic rock, hard rock)": the two names most voted for, when they say more
  /// than the genre itself. Votes a family's word gave are said: "12 of 14 votes on MusicBrainz, 6 of them for rock
  /// (heavy metal)".
  fn says(&self, broad: &str) -> String {
    let mut names = self.names.get(broad).cloned().unwrap_or_default();
    names.retain(|(n, _)| genre_key(n) != genre_key(broad));
    names.sort_by_key(|(n, count)| (std::cmp::Reverse(*count), *n));
    let names: Vec<&str> = names.iter().take(2).map(|(n, _)| *n).collect();
    let (votes, total) = (self.votes(broad), self.total());
    let unit = if total == 1 { "vote" } else { "votes" };
    let mut out = format!("{votes} of {total} {unit} on MusicBrainz");
    if let Some((word, n)) = self.moved.get(broad) {
      out += &format!(", {n} of them for {word}");
    }
    if !names.is_empty() {
      out += &format!(" ({})", names.join(", "));
    }
    out
  }
}

fn none(code: ReasonCode, text: &str) -> Reason {
  Reason::new(code, text)
}

/// Decides from the song's own votes, its album's and its artist's.
pub(crate) fn decide(e: &Evidence, album: Option<&Album>, artist: &Votes) -> std::result::Result<Found, Reason> {
  let mut votes = e.votes.clone();
  // An album says nothing about a remix on it, nor does the artist; somebody else's says nothing at all.
  let album = album.filter(|a| !e.restyled && a.artists.contains(&e.artist));
  if let Some(a) = album {
    votes.add(&a.votes);
  }
  let song = Tally::of(&votes);
  let own = Tally::of(&e.votes);
  let by = Tally::of(artist);
  let (winner, artists) = (song.winner(), by.winner());
  let found = |genre: &'static str, confidence, why: String| {
    let doubt = match (e.sure, e.composer) {
      (true, false) => "",
      (false, _) => " The match with MusicBrainz is not exact.",
      (true, true) => " The artist is a composer, so someone else may play the song.",
    };
    let confidence = if doubt.is_empty() {
      confidence
    } else {
      Confidence::Medium
    };
    let why = format!("{why}{doubt}");
    debug_assert!(BROAD_GENRES.contains(&genre));
    Ok(Found { genre, confidence, why })
  };

  // Music of a film or game: only a soundtrack of the song's own artist, and never certain. No official name of
  // a genre stands for it, so votes alone never say so.
  let own_soundtrack = album.is_some_and(|a| a.soundtrack);
  if own_soundtrack && winner.is_some_and(|w| ["Classical", "Ambient", ELECTRONIC].contains(&w)) {
    let why = "On a soundtrack by the artist.".to_string();
    return found(FILM, Confidence::Medium, why);
  }
  if let Some(w) = winner {
    let same = artists == Some(w);
    let says = song.says(w);
    // An album of another style must not outvote a song people voted for.
    let agrees = own.total() < ENOUGH || (own.winner() == Some(w) && own.share(w, 60));
    if e.restyled {
      if song.total() >= ENOUGH && song.share(w, 60) {
        return found(w, Confidence::Medium, format!("{says}, for this version."));
      }
    } else if song.total() >= ENOUGH && song.share(w, 60) && same && agrees {
      return found(w, Confidence::High, format!("{says}, and its artist is {w} too."));
    } else if song.total() >= ENOUGH && song.share(w, 50) && song.votes(w) >= song.second(w) + 2 && by.share(w, 20) {
      return found(w, Confidence::Medium, format!("{says}."));
    } else if same && song.total() >= 3 && song.share(w, 40) {
      return found(w, Confidence::Medium, format!("{says}, and its artist is {w} too."));
    }
  }
  if song.total() == 0 && e.plain {
    if let Some(w) = artists.filter(|w| by.total() >= ENOUGH && by.share(w, 70)) {
      let why = format!("From the artist, not this song: {}.", by.says(w));
      return found(w, Confidence::Medium, why);
    }
  }
  Err(match (song.total(), song.outside || by.outside) {
    (0, _) if by.total() > 0 => none(
      ReasonCode::NoGenre,
      "MusicBrainz has no genre for this song, only some for its artist.",
    ),
    (0, true) => none(
      ReasonCode::NoGenre,
      "MusicBrainz has only genres the app does not use for this song.",
    ),
    (0, false) => none(ReasonCode::NoGenre, "MusicBrainz has no genre for this song."),
    (1..=2, _) => none(ReasonCode::Unsure, "Too few votes on MusicBrainz to be sure."),
    _ => none(ReasonCode::Unsure, "The votes on MusicBrainz disagree."),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Made-up votes: "rock 5, hard rock 2".
  fn votes(text: &str) -> Votes {
    let mut v = Votes::default();
    for part in text.split(", ").filter(|p| !p.is_empty()) {
      let (name, n) = part.rsplit_once(' ').unwrap();
      v.give(name, n.parse().unwrap());
    }
    v
  }

  fn song(text: &str) -> Evidence {
    Evidence {
      votes: votes(text),
      plain: true,
      restyled: false,
      sure: true,
      composer: false,
      artist: "a".into(),
      album: None,
    }
  }

  fn album(text: &str) -> Album {
    Album {
      votes: votes(text),
      artists: vec!["a".into()],
      ..Album::default()
    }
  }

  /// The genre and how sure, or the reason for none.
  fn ask(e: &Evidence, a: Option<&Album>, by: &str) -> std::result::Result<(&'static str, Confidence), ReasonCode> {
    decide(e, a, &votes(by))
      .map(|f| (f.genre, f.confidence))
      .map_err(|r| r.code)
  }

  use Confidence::{High, Medium};
  use ReasonCode::{NoGenre, Unsure};

  #[test]
  fn the_thresholds() {
    for (by_song, by_artist, want) in [
      // Four votes, 60 percent, the artist too.
      ("hard rock 4", "rock 9", Ok(("Rock", High))),
      ("hard rock 3, jazz 2", "rock 9", Ok(("Rock", High))),
      ("hard rock 3", "rock 9", Ok(("Rock", Medium))),
      ("hard rock 3, jazz 1", "rock 9", Ok(("Rock", High))),
      ("hard rock 59, jazz 41", "rock 9", Ok(("Rock", Medium))),
      ("hard rock 2, jazz 1, blues 1, ska 1", "rock 9", Ok(("Rock", Medium))),
      ("hard rock 3, jazz 2, blues 2, ska 1", "rock 9", Err(Unsure)),
      ("hard rock 1, jazz 0", "rock 9", Err(Unsure)),
      ("hard rock 2", "rock 9", Err(Unsure)),
      // The artist's winner is another, or a tie.
      ("hard rock 6", "jazz 7, rock 3", Ok(("Rock", Medium))),
      ("hard rock 6", "jazz 5, rock 5", Ok(("Rock", Medium))),
      ("hard rock 6", "jazz 9, rock 1", Err(Unsure)),
      ("hard rock 6", "", Err(Unsure)),
      ("hard rock 3, jazz 2, ska 1", "jazz 6, rock 4", Err(Unsure)),
      ("hard rock 4, jazz 2, ska 1", "jazz 6, rock 4", Ok(("Rock", Medium))),
      // A tie has no winner.
      ("hard rock 5, jazz 5", "rock 9", Err(Unsure)),
      // Only the artist.
      ("", "rock 7, jazz 3", Ok(("Rock", Medium))),
      ("", "rock 6, jazz 4", Err(NoGenre)),
      ("", "rock 3", Err(NoGenre)),
      ("", "", Err(NoGenre)),
      // Votes that say nothing of a genre the app has.
      ("instrumental 5, party 9, live 3", "rock 4", Ok(("Rock", Medium))),
      ("instrumental 5", "", Err(NoGenre)),
      // Names that are no official genre count for nothing.
      ("Film Score 9, Worldwide 9", "rock 1", Err(NoGenre)),
    ] {
      assert_eq!(ask(&song(by_song), None, by_artist), want, "{by_song} / {by_artist}");
    }
  }

  #[test]
  fn the_albums_votes_count_with_the_songs() {
    let theirs = Album {
      artists: vec!["b".into()],
      ..album("hard rock 9")
    };
    assert_eq!(ask(&song("rock 1"), Some(&theirs), "rock 5"), Err(Unsure));
    let own = album("hard rock 3");
    assert_eq!(ask(&song("rock 1"), Some(&own), "rock 5"), Ok(("Rock", High)));
    assert_eq!(
      ask(&song(""), Some(&album("hard rock 4")), "rock 5"),
      Ok(("Rock", High))
    );
    assert_eq!(ask(&song("rock 3"), Some(&album("jazz 4")), "rock 5"), Err(Unsure));
  }

  /// "rock", "electronic" and "reggae" go to the child that the other votes speak for.
  #[test]
  fn a_familys_word_goes_to_its_strongest_child() {
    for (by_song, want) in [
      ("rock 4, heavy metal 2", "Metal"),
      ("rock 5, heavy metal 2", "Rock"),
      ("rock 4, heavy metal 2, hard rock 3", "Rock"),
      ("rock 4, indie rock 3, grunge 3, hard rock 5", "Indie & Alternative"),
      ("electronic 6, ambient 4", "Ambient"),
      ("electronic 6, house 2, techno 2, idm 1", "House & Techno"),
      ("electronic 9, techno 2", "Electronic"),
      ("reggae 4, dub 5", "Dub"),
      ("reggae 4, dub 4, ska 1", "Reggae"),
      ("reggae 4, dub 1", "Reggae"),
      ("reggae 6", "Reggae"),
      // Reggae singers with a few dub records.
      ("dub 3, reggae 3, roots reggae 2", "Reggae"),
      ("reggae 6, dub poetry 5, dub 1", "Reggae"),
      ("rock 4", "Rock"),
    ] {
      let t = Tally::of(&votes(by_song));
      assert_eq!(t.winner(), Some(want), "{by_song}");
    }
    let t = Tally::of(&votes("rock 4, heavy metal 2"));
    assert_eq!((t.total(), t.votes("Metal"), t.votes("Rock")), (6, 6, 0));
  }

  /// The album's votes never outvote the song's own.
  #[test]
  fn an_album_of_another_style_makes_no_certain_answer() {
    let mixed = song("reggae 5, roots reggae 4, dub 4, hardcore punk 11");
    let punk = album("hardcore punk 9, punk 4");
    assert_eq!(ask(&mixed, Some(&punk), "hardcore punk 9"), Ok(("Punk", Medium)));
    // Too few votes of its own to say anything against it.
    let quiet = song("reggae 3");
    assert_eq!(ask(&quiet, Some(&punk), "hardcore punk 9"), Ok(("Punk", High)));
    let same = song("hardcore punk 3, reggae 1");
    assert_eq!(ask(&same, Some(&punk), "hardcore punk 9"), Ok(("Punk", High)));
    let tied = song("hardcore punk 2, reggae 2");
    assert_eq!(ask(&tied, Some(&punk), "hardcore punk 9"), Ok(("Punk", Medium)));
  }

  #[test]
  fn one_genre_counts_under_one_spelling() {
    let spelled = song("hip-hop 1, hip hop 1, hiphop 1, hip-hop/rap 1");
    assert_eq!(ask(&spelled, None, "hip hop 1"), Err(Unsure));
    let t = Tally::of(&votes("hip-hop 4, hip hop 5, hiphop 2, psy-trance 3, psytrance 2"));
    assert_eq!((t.votes("Hip-Hop"), t.votes("House & Techno")), (5, 2));
    assert_eq!(t.says("Hip-Hop"), "5 of 7 votes on MusicBrainz");
  }

  #[test]
  fn film_music_needs_a_soundtrack_of_the_artists_own_and_is_never_certain() {
    let own = |text: &str| Album {
      soundtrack: true,
      ..album(text)
    };
    for by in ["orchestral 6", "ambient 6", "electronic 6"] {
      let got = ask(&song(by), Some(&own("")), by);
      assert_eq!(got, Ok((FILM, Medium)), "{by}");
    }
    // The songs of a musical film stay what they are.
    assert_eq!(ask(&song("soul 6"), Some(&own("")), "soul 6"), Ok(("Soul & R&B", High)));
    assert_eq!(ask(&song("jazz 6"), Some(&own("")), "jazz 6"), Ok(("Jazz", High)));
    assert_eq!(ask(&song(""), Some(&own("")), "soul 6"), Ok(("Soul & R&B", Medium)));
    // Somebody else's soundtrack, or no soundtrack at all.
    let theirs = Album {
      artists: vec!["b".into()],
      ..own("")
    };
    assert_eq!(
      ask(&song("ambient 6"), Some(&theirs), "ambient 6"),
      Ok(("Ambient", High))
    );
    assert_eq!(ask(&song("ambient 6"), None, "ambient 6"), Ok(("Ambient", High)));
    let official = include_str!("../genres/table.tsv").lines();
    assert_eq!(official.filter(|l| l.ends_with(FILM)).count(), 0);
  }

  #[test]
  fn italian_songwriters_only_when_the_votes_say_so() {
    let it = "singer-songwriter 4, folk 2";
    assert_eq!(ask(&song(it), None, it), Ok(("Singer-Songwriter", High)));
    let it = "canzone d'autore 4, folk 2";
    assert_eq!(ask(&song(it), None, it), Ok(("Italian Songwriters", High)));
  }

  #[test]
  fn another_version_rests_on_its_own_votes() {
    let remix = Evidence {
      plain: false,
      restyled: true,
      ..song("techno 5")
    };
    // The album and the artist are a pop song's.
    assert_eq!(
      ask(&remix, Some(&album("pop 9")), "pop 9"),
      Ok(("House & Techno", Medium))
    );
    let quiet = Evidence {
      votes: Votes::default(),
      ..remix
    };
    assert_eq!(ask(&quiet, Some(&album("pop 9")), "pop 9"), Err(NoGenre));
    // A live one is the same song, but is not named after its artist alone.
    let live = Evidence {
      plain: false,
      ..song("")
    };
    assert_eq!(ask(&live, Some(&album("hard rock 5")), "rock 9"), Ok(("Rock", High)));
    assert_eq!(ask(&live, None, "rock 9"), Err(NoGenre));
  }

  #[test]
  fn a_song_that_is_not_quite_the_same_is_never_certain() {
    let odd = Evidence {
      sure: false,
      ..song("hard rock 6")
    };
    let composed = Evidence {
      composer: true,
      ..song("hard rock 6")
    };
    for (e, why) in [(odd, "is not exact."), (composed, "someone else may play the song.")] {
      let found = decide(&e, None, &votes("rock 5")).unwrap();
      assert_eq!((found.genre, found.confidence), ("Rock", Medium));
      assert!(found.why.ends_with(why), "{}", found.why);
    }
  }

  #[test]
  fn the_reasons_are_plain() {
    let why = |e: &Evidence, by: &str| match decide(e, None, &votes(by)) {
      Ok(f) => f.why,
      Err(r) => r.text,
    };
    assert_eq!(
      why(
        &song("hard rock 4, classic rock 2, glam rock 1, jazz 1, rock 3"),
        "rock 5"
      ),
      "10 of 11 votes on MusicBrainz (hard rock, classic rock), and its artist is Rock too."
    );
    assert_eq!(why(&song("jazz 4"), "jazz 2, rock 8"), "4 of 4 votes on MusicBrainz.");
    assert_eq!(
      why(&song("rock 4, heavy metal 2, jazz 1"), "heavy metal 5"),
      "6 of 7 votes on MusicBrainz, 4 of them for rock (heavy metal), and its artist is Metal too."
    );
    assert_eq!(
      why(&song(""), "jazz 4"),
      "From the artist, not this song: 4 of 4 votes on MusicBrainz."
    );
    assert_eq!(why(&song(""), ""), "MusicBrainz has no genre for this song.");
    assert_eq!(
      why(&song("jazz 5, rock 5"), "jazz 4"),
      "The votes on MusicBrainz disagree."
    );
    assert_eq!(
      why(&song("jazz 1"), "jazz 4"),
      "Too few votes on MusicBrainz to be sure."
    );
  }

  #[test]
  fn odd_votes_do_no_harm() {
    let list: Vec<VotedIn> = serde_json::from_str(
      r#"[{"name":"Rock","count":3},{"name":"rock","count":2},{"name":"jazz","count":0},{"name":"ska","count":-4},
          {"name":"","count":5},{"count":9},{"name":"blues"},{"name":"pop","count":99999999999}]"#,
    )
    .unwrap();
    assert_eq!(Votes::read(Some(&list)), votes("rock 5"));
    assert_eq!(Votes::read(None), Votes::default());
    let mut many = votes("rock 4294967295");
    many.add(&votes("rock 4294967295, hard rock 4294967295"));
    assert_eq!(Tally::of(&many).votes("Rock"), 2 * u64::from(u32::MAX), "no overflow");
  }

  #[test]
  fn the_families_are_of_the_table() {
    for (word, parent, children) in FAMILIES {
      let g = official_genre(word).unwrap();
      assert_eq!((g.name, g.broad, g.official), (word, Some(parent), true));
      assert!(children.iter().all(|c| BROAD_GENRES.contains(c)));
    }
    for b in [ROCK, ELECTRONIC, REGGAE, FILM] {
      assert!(BROAD_GENRES.contains(&b));
    }
  }
}
