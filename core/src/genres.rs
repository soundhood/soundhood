//! Genre text: the one place that says what a genre tag holds.
//!
//! [`split_genres`] takes the text of a tag apart, [`genre_key`] says when two spellings are one genre,
//! [`known_genre`] which texts are real genres and what broad genre they belong to, [`listed_genres`]
//! what a song is listed under, [`is_keyword_list`] which texts are a video's keywords,
//! [`is_placeholder`] which stand for no genre, and [`genre_tag`] whether a song still lacks one. The song
//! lists, the clean-up and the lookups ask here, so they agree. No file is ever changed from here: a tag
//! keeps its own text.

mod table;

pub use table::{known_genre, official_genre, KnownGenre, BROAD_GENRES};

use crate::index::artists::{fold_name, split_artists};
use lofty::id3::v1::GENRES;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The upload categories of YouTube that are no music genre. "Comedy" is left out: it is a real
/// (ID3v1) genre too, so it is kept.
pub const VIDEO_CATEGORIES: [&str; 14] = [
  "Film & Animation",
  "Autos & Vehicles",
  "Music",
  "Pets & Animals",
  "Sports",
  "Travel & Events",
  "Gaming",
  "People & Blogs",
  "Entertainment",
  "News & Politics",
  "Howto & Style",
  "Education",
  "Science & Technology",
  "Nonprofits & Activism",
];

/// Texts programs write for "no genre". "Other" is left out: it is a real (ID3v1) genre.
const NO_GENRE: [&str; 13] = [
  "Unknown",
  "<unknown>",
  "n/a",
  "None",
  "Unknown Genre",
  "No Genre",
  "Genre",
  "Default",
  "Undefined",
  "Unclassified",
  "Misc",
  "Miscellaneous",
  "Various",
];

/// Spellings of one genre that differ by more than case, spaces and hyphens: their folded form, and
/// the genre they are. A genre is only ever joined with another spelling of itself, never with a
/// broader one.
const ALIASES: [(&str, &str); 26] = [
  ("hiphop/rap", "Hip-Hop"),
  ("rap/hiphop", "Hip-Hop"),
  ("hiphop&rap", "Hip-Hop"),
  ("rap&hiphop", "Hip-Hop"),
  ("r&b/soul", "Soul & R&B"),
  ("soul/r&b", "Soul & R&B"),
  ("rnb/soul", "Soul & R&B"),
  ("soul/rnb", "Soul & R&B"),
  ("r&b&soul", "Soul & R&B"),
  ("rnb&soul", "Soul & R&B"),
  ("soul&rnb", "Soul & R&B"),
  ("rnb", "R&B"),
  ("r'n'b", "R&B"),
  ("randb", "R&B"),
  ("rhythm&blues", "R&B"),
  ("rhythmandblues", "R&B"),
  ("drumandbass", "Drum & Bass"),
  ("drumnbass", "Drum & Bass"),
  ("drum'n'bass", "Drum & Bass"),
  ("d&b", "Drum & Bass"),
  ("dnb", "Drum & Bass"),
  ("rockandroll", "Rock & Roll"),
  ("rocknroll", "Rock & Roll"),
  ("rock'n'roll", "Rock & Roll"),
  ("singer/songwriter", "Singer-Songwriter"),
  ("singer&songwriter", "Singer-Songwriter"),
];

/// The genre is only a video category (what the clean-up may take out).
pub fn is_video_category(genre: &str) -> bool {
  let g = genre.trim();
  VIDEO_CATEGORIES.iter().any(|c| c.eq_ignore_ascii_case(g))
}

/// The text stands for no genre: a video category, or a word programs write when they know none.
pub fn is_placeholder(genre: &str) -> bool {
  let g = genre.trim();
  g.is_empty() || is_video_category(g) || NO_GENRE.iter().any(|n| n.eq_ignore_ascii_case(g))
}

/// The genres a tag's text names, in its order, each once and by its [`genre_name`]; empty when it
/// names none, or only placeholders. They need not be real genres ([`known_genre`]).
///
/// `;` and NUL separate the values of a tag; inside one, `,`, `|` and a `/` with spaces around it separate
/// genres, but not inside brackets ("Techno (Raw / Deep / Hypnotic)") and not in a name of the table ("Folk,
/// World, & Country"). A tight `/` ("Hip-Hop/Rap", "Singer/Songwriter") and `&` are part of a name, and a value
/// with a piece that starts with `&` is one genre. ID3 numeric codes become their names where ID3 has them: the
/// whole value ("17") or in brackets at its start ("(17)", "(4)Eurodisco"). Any other number is a text.
pub fn split_genres(raw: &str) -> Vec<String> {
  let mut out = texts(raw);
  out.retain(|t| !is_placeholder(t));
  out
}

/// Every text in a tag, placeholders too, each once.
fn texts(raw: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut seen = HashSet::new();
  for value in raw.split([';', '\0']).map(str::trim) {
    let (codes, text) = match code_name(value) {
      Some(name) => (vec![name], ""),
      None => leading_codes(value),
    };
    for piece in codes.into_iter().chain(pieces(text)) {
      // A piece without a letter or a digit ("-") names nothing.
      if !piece.chars().any(char::is_alphanumeric) {
        continue;
      }
      let name = genre_name(piece);
      if seen.insert(genre_key(&name)) {
        out.push(name);
      }
    }
  }
  out
}

/// The broad genres one genre text stands for; `None` when it is no known genre. A tight `/` is part of a
/// name ("Singer/Songwriter"); only a text that is no name as a whole, and whose parts all are, is the
/// genres on both sides ("Rock/Blues").
fn broad_of(text: &str) -> Option<Vec<&'static str>> {
  if let Some(g) = known_genre(text) {
    return Some(g.broad.into_iter().collect());
  }
  if !text.contains('/') {
    return None;
  }
  let parts: Option<Vec<KnownGenre>> = text.split('/').map(known_genre).collect();
  Some(parts?.into_iter().filter_map(|g| g.broad).collect())
}

/// The texts that name the song itself. One of them in the genre tag is no genre.
#[derive(Clone, Copy, Debug, Default)]
pub struct SongNames<'a> {
  pub title: &'a str,
  pub artist: &'a str,
  pub album: &'a str,
}

impl SongNames<'_> {
  fn holds(&self, text: &str) -> bool {
    let key = genre_key(text);
    let same = |t: &str| genre_key(t) == key;
    same(self.title) || same(self.album) || same(self.artist) || split_artists(self.artist).iter().any(|(a, _)| same(a))
  }
}

/// Words of videos, sets and players. A text with one of them is no genre someone gave a song.
const VIDEO_WORDS: [&str; 26] = [
  "album", "audio", "cover", "covers", "dj", "episode", "hd", "hits", "hq", "live", "lyric", "lyrics", "mix", "mixes",
  "mixtape", "official", "other", "playlist", "remix", "remixes", "session", "sessions", "set", "sets", "video",
  "videos",
];

/// The longest text that is taken for a genre of the user's own.
const OWN_MAX_CHARS: usize = 40;
const OWN_MAX_WORDS: usize = 4;

/// A text that is no broad genre, alone in its tag, may be a genre the user keeps ("Dungeon Swing").
fn reads_as_a_genre(text: &str, song: &SongNames) -> bool {
  text.chars().count() <= OWN_MAX_CHARS
    && words(text).count() <= OWN_MAX_WORDS
    && text.chars().any(char::is_alphabetic)
    && !text.contains(['#', '@', ':', '|'])
    && !has_video_word(text)
    && !song.holds(text)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
  text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

fn has_video_word(text: &str) -> bool {
  words(text).any(|w| VIDEO_WORDS.contains(&fold_name(w).as_str()))
}

/// What a song is listed under, from the text of its genre tag: the broad genres of the real genres the
/// tag names, each once, in its order. A text that is no known genre (an artist, an album, a keyword)
/// lists the song under nothing.
///
/// One exception, so that a genre the user typed in does not vanish: when the tag holds exactly one
/// text and that has no broad genre, the song is listed under that text itself. It must be short, without
/// a word of videos ("mix", "set", "official"), and must not name the song, its artist or its album. A
/// list of keywords is never one text. Empty: the song has no genre yet.
pub fn listed_genres(raw: &str, song: &SongNames) -> Vec<String> {
  let all = texts(raw);
  let mut out: Vec<String> = Vec::new();
  for broad in all.iter().filter_map(|t| broad_of(t)).flatten() {
    if !out.iter().any(|b| b == broad) {
      out.push(broad.to_string());
    }
  }
  if let ([only], true) = (&all[..], out.is_empty()) {
    if !is_placeholder(only) && reads_as_a_genre(only, song) {
      out.push(only.clone());
    }
  }
  out
}

/// A list of keywords has at least this many texts that are no known genre, ...
const KEYWORDS_FROM: usize = 3;
/// ... of which at least this many are clearly a video's, ...
const SIGNS_FROM: usize = 2;
/// ... and this many texts in all make it a long one.
const LONG_FROM: usize = 10;

/// True when the genre values of a file, taken together, are clearly a list of a video's keywords. Placeholders do
/// not count. At least three texts are no known genre, and:
/// - two of those are clearly of a video: they have one of its words ("mix", "dj", "official") or are the song's own
///   title, artist or album. A short list (under ten texts) must not start with a real genre or name two of them:
///   "Classical; Piano; Chopin; Nocturnes" is somebody's own tag.
/// - Or it is a long list that does not start with a real genre and names one at most.
pub fn is_keyword_list<S: AsRef<str>>(values: &[S], song: &SongNames) -> bool {
  let all = split_genres(&joined(values));
  let (real, unknown): (Vec<&String>, Vec<&String>) = all.iter().partition(|t| broad_of(t).is_some());
  if unknown.len() < KEYWORDS_FROM {
    return false;
  }
  let signs = unknown.iter().filter(|t| has_video_word(t) || song.holds(t)).count() >= SIGNS_FROM;
  let long = all.len() >= LONG_FROM;
  let own = real.len() >= 2 || broad_of(&all[0]).is_some();
  (signs && (long || !own)) || (long && !own)
}

fn joined<S: AsRef<str>>(values: &[S]) -> String {
  values.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(";")
}

/// What the genre values of one file say, for a lookup.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GenreTag {
  Missing,
  /// Nothing but video categories and words for "unknown".
  Placeholder,
  /// A video's keywords ([`is_keyword_list`]), a real genre among them or not.
  Keywords,
  /// Texts that list the song under nothing ("dj set", "Other", two names nobody knows): the user decides.
  Unclear,
  /// A genre, or a text that may be the user's own: never written over.
  Real,
}

/// Reads all genre values of one file together. A song that is listed under something ([`listed_genres`]) is
/// `Real` or has `Keywords`; any other is under "No genre yet" and never `Real`.
pub fn genre_tag<S: AsRef<str>>(values: &[S], song: &SongNames) -> GenreTag {
  let says = |v: &S| !v.as_ref().trim().is_empty();
  if !values.iter().any(says) {
    GenreTag::Missing
  } else if values.iter().all(|v| split_genres(v.as_ref()).is_empty()) {
    GenreTag::Placeholder
  } else if is_keyword_list(values, song) {
    GenreTag::Keywords
  } else if listed_genres(&joined(values), song).is_empty() {
    GenreTag::Unclear
  } else {
    GenreTag::Real
  }
}

/// How one genre is written in the app: a known other spelling as the genre it is, anything else as the tag
/// has it (runs of spaces as one). Two names with the same [`genre_key`] may still differ in case, spaces and
/// hyphens. A number is a name here: only [`split_genres`] knows where one is an ID3 code.
pub fn genre_name(genre: &str) -> String {
  match alias(&fold(genre)) {
    Some(name) => name.to_string(),
    None => genre.split_whitespace().collect::<Vec<_>>().join(" "),
  }
}

/// The matching form of one genre: two spellings are one genre when their keys are equal. Case,
/// accents, spaces and hyphens do not count, and known other spellings share the key of the genre
/// they are.
pub fn genre_key(genre: &str) -> String {
  let key = fold(genre);
  match alias(&key) {
    Some(name) => fold(name),
    None => key,
  }
}

/// Lower case without accents, spaces, hyphens and underscores; every apostrophe as `'`.
/// `app/src/lib/genres.ts` has the same rule, held to `tools/screenshot/genre-keys.json`.
fn fold(genre: &str) -> String {
  fold_name(genre)
    .chars()
    .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '\u{2010}'..='\u{2015}'))
    .map(|c| match c {
      '\u{2018}' | '\u{2019}' | '`' => '\'',
      c => c,
    })
    .collect()
}

fn alias(key: &str) -> Option<&'static str> {
  ALIASES.iter().find(|(from, _)| *from == key).map(|(_, name)| *name)
}

/// The name of an ID3 genre code: "17", "RX" (remix) or "CR" (cover).
fn code_name(genre: &str) -> Option<&'static str> {
  match genre {
    "RX" => Some("Remix"),
    "CR" => Some("Cover"),
    n if !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) => {
      n.parse::<usize>().ok().and_then(table::numbered)
    }
    _ => None,
  }
}

/// The names of the codes in brackets a value starts with ("(4)(17)"), and the text after them.
fn leading_codes(value: &str) -> (Vec<&'static str>, &str) {
  let mut codes = Vec::new();
  let mut rest = value;
  while let Some((code, after)) = rest.strip_prefix('(').and_then(|r| r.split_once(')')) {
    let Some(name) = code_name(code) else {
      break;
    };
    codes.push(name);
    rest = after.trim_start();
  }
  (codes, rest)
}

/// The genres in one value.
fn pieces(value: &str) -> Vec<&str> {
  if known_genre(value).is_some() {
    return vec![value.trim()];
  }
  let mut out = Vec::new();
  for part in cut(value, |c, _, _| matches!(c, ',' | '|')) {
    if known_genre(part).is_some() {
      out.push(part);
      continue;
    }
    out.extend(cut(part, |c, before, after| {
      c == '/' && before.ends_with(char::is_whitespace) && after.starts_with(char::is_whitespace)
    }));
  }
  if out.iter().any(|p| p.starts_with('&')) {
    return vec![value.trim()];
  }
  out.retain(|p| !p.is_empty());
  out
}

/// `text` cut at each sign `apart` says, which is also given the text before and after it. Never inside brackets.
fn cut(text: &str, apart: impl Fn(char, &str, &str) -> bool) -> Vec<&str> {
  let mut depth = 0;
  // A bracket without its other half is a sign like any other.
  let paired = text.chars().all(|c| {
    depth += bracket(c);
    depth >= 0
  }) && depth == 0;
  let mut out = Vec::new();
  let (mut from, mut inside) = (0, 0);
  for (i, c) in text.char_indices() {
    inside += if paired { bracket(c) } else { 0 };
    let after = i + c.len_utf8();
    if inside == 0 && apart(c, &text[..i], &text[after..]) {
      out.push(text[from..i].trim());
      from = after;
    }
  }
  out.push(text[from..].trim());
  out
}

fn bracket(c: char) -> i32 {
  match c {
    '(' | '[' => 1,
    ')' | ']' => -1,
    _ => 0,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn split(raw: &str) -> Vec<String> {
    split_genres(raw)
  }

  #[test]
  fn several_genres_in_one_tag() {
    for raw in [
      "Jazz; Ambient",
      "Jazz;Ambient",
      "Jazz, Ambient",
      "Jazz,Ambient",
      "Jazz / Ambient",
      "Jazz\0Ambient",
      " Jazz ;; Ambient ; ",
    ] {
      assert_eq!(split(raw), ["Jazz", "Ambient"], "{raw:?}");
    }
    assert_eq!(
      split("Rock; Jazz, Ambient / Dub\0Ska"),
      ["Rock", "Jazz", "Ambient", "Dub", "Ska"]
    );
    for nothing in ["", " ; , / ", "-", "?"] {
      assert!(split(nothing).is_empty(), "{nothing:?}");
    }
  }

  #[test]
  fn a_tight_slash_and_an_ampersand_are_part_of_a_name() {
    assert_eq!(split("Pop/Funk"), ["Pop/Funk"]);
    assert_eq!(split("Rock /Pop"), ["Rock /Pop"], "a space on one side only");
    assert_eq!(split("Drum & Bass"), ["Drum & Bass"]);
    assert_eq!(split("Folk, World, & Country"), ["Folk, World, & Country"]);
    assert_eq!(
      split("Folk, World, & Country; Jazz, Dub"),
      ["Folk, World, & Country", "Jazz", "Dub"]
    );
  }

  #[test]
  fn other_spellings_are_one_genre() {
    assert_eq!(split("Hip-Hop/Rap"), ["Hip-Hop"]);
    assert_eq!(split("R&B/Soul"), ["Soul & R&B"]);
    assert_eq!(split("Singer/Songwriter"), ["Singer-Songwriter"]);
    for same in [
      &["Hip-Hop", "hip hop", "HipHop", "HIP_HOP", "Hip-Hop/Rap", "rap/hip hop"][..],
      &["R&B", "r & b", "RnB", "R\u{2019}n\u{2019}B", "Rhythm & Blues"],
      &["Soul & R&B", "R&B/Soul", "R & B/Soul", "soul&rnb"],
      &[
        "Drum & Bass",
        "Drum and Bass",
        "drum n bass",
        "Drum\u{2019}n\u{2019}Bass",
        "D&B",
      ],
      &[
        "Rock & Roll",
        "Rock \u{2019}n\u{2019} Roll",
        "rock and roll",
        "Rock'n'Roll",
      ],
      &["Post-Rock", "post rock", "Postrock"],
      &["M\u{fa}sica popular", "Musica Popular"],
      &["Rock", "17", "(17)", "ROCK"],
    ] {
      for s in same {
        let names = split(s);
        assert_eq!(names.len(), 1, "{s}");
        assert_eq!(genre_key(&names[0]), genre_key(same[0]), "{s}");
      }
    }
    // Kept apart: a broader genre is not another spelling.
    for (a, b) in [
      ("R&B", "Soul & R&B"),
      ("Rap", "Hip-Hop"),
      ("Indie", "Indie Rock"),
      ("Dub", "Dubstep"),
      ("Pop", "Jpop"),
    ] {
      assert_ne!(genre_key(a), genre_key(b), "{a} and {b}");
    }
    // The first spelling in the tag is kept, and said once.
    assert_eq!(split("hip hop; Hip-Hop; Jazz"), ["hip hop", "Jazz"]);
    assert_eq!(split("  Melodic   Techno "), ["Melodic Techno"]);
    assert!(
      ALIASES.iter().all(|(from, _)| fold(from) == *from),
      "the table is written folded"
    );
    assert!(ALIASES.iter().all(|(_, to)| alias(&fold(to)).is_none()), "no chains");
  }

  #[test]
  fn id3_codes_become_names() {
    assert_eq!(split("17"), ["Rock"]);
    assert_eq!(split("(17)"), ["Rock"]);
    assert_eq!(split("(17)Rock"), ["Rock"]);
    assert_eq!(split("(4)Eurodisco"), ["Disco", "Eurodisco"]);
    assert_eq!(split("(7)(8)"), ["Hip-Hop", "Jazz"]);
    assert_eq!(split("17; 8"), ["Rock", "Jazz"]);
    assert_eq!(split("(RX)"), ["Remix"]);
    assert_eq!(split("12"), ["Other"], "a real ID3 genre");
    for text in ["(Nu) Jazz", "192", "1980", "80s", "(999)"] {
      assert_eq!(split(text), [text], "no code");
    }
  }

  /// Beside other texts a number is an album's name, a tempo or a year.
  #[test]
  fn a_number_in_a_list_is_no_code() {
    for (raw, want) in [
      ("Adele, 21", &[][..]),
      ("Adele, 25, Hello", &[]),
      ("Adele, 30", &[]),
      ("Maroon 5, 80, 90", &[]),
      ("17, 8", &[]),
      ("Rock, 21", &["Rock"]),
      ("Rock (21)", &["Rock (21)"]),
      ("21", &["Reggae"]),
      ("17; 8", &["Rock", "Jazz"]),
      ("(17)(8)", &["Rock", "Jazz"]),
      ("(4)Eurodisco, 21", &["Funk & Disco"]),
    ] {
      assert_eq!(listed(raw), want, "{raw}");
    }
    let adele = SongNames {
      album: "25",
      title: "Hello",
      artist: "Adele",
    };
    assert!(is_keyword_list(&["Adele, 25, Hello"], &adele));
    assert_eq!(known_genre("17"), None);
    assert_eq!(genre_name("17"), "17");
  }

  #[test]
  fn brackets_and_names_of_the_table_are_never_cut() {
    for one in [
      "Techno (Raw / Deep / Hypnotic)",
      "Techno (Peak Time / Driving)",
      "Trance (Raw / Deep / Hypnotic)",
      "Trance (Main Floor)",
      "Electro (Classic / Detroit / Modern)",
      "140 / Deep Dubstep / Grime",
      "Hard Dance / Hardcore / Neo Rave",
      "Odd [a, b / c]",
    ] {
      assert_eq!(split(one), [one]);
      assert_eq!(split(&format!("Jazz, {one}; Dub")).len(), 3, "{one}");
      assert!(!is_keyword_list(&[one], &SongNames::default()), "{one}");
      assert_eq!(listed(one).len(), 1, "{one}");
    }
    assert_eq!(listed("Techno (Raw / Deep / Hypnotic)"), ["House & Techno"]);
    assert_eq!(listed("140 / Deep Dubstep / Grime"), ["Drum & Bass and Dubstep"]);
    assert_eq!(listed("Roots/Lovers Rock/One Drop"), ["Reggae"]);
    assert_eq!(
      split("Blues Rock | Hard Rock | Rock"),
      ["Blues Rock", "Hard Rock", "Rock"]
    );
    assert_eq!(split("Jazz|Ambient"), ["Jazz", "Ambient"]);
    // A bracket that never closes holds nothing together.
    assert_eq!(split("Jazz (live, Ambient"), ["Jazz (live", "Ambient"]);
    assert_eq!(split("Jazz), (Ambient"), ["Jazz)", "(Ambient"]);
  }

  #[test]
  fn placeholders_are_no_genre() {
    for c in VIDEO_CATEGORIES {
      assert!(is_video_category(c) && is_placeholder(c), "{c}");
      assert!(split(&format!(" {} ", c.to_lowercase())).is_empty(), "{c}");
    }
    assert!(NO_GENRE.iter().all(|n| known_genre(n).is_none()));
    for p in [
      "",
      " ",
      "Unknown",
      "unknown",
      "<unknown>",
      "N/A",
      "none",
      "Unknown Genre",
      "no genre",
      "Genre",
      "Default",
      "undefined",
      "Unclassified",
      "Misc",
      "Miscellaneous",
      "Various",
    ] {
      assert!(is_placeholder(p) && split(p).is_empty(), "{p:?}");
      assert!(!is_video_category(p), "the clean-up keeps {p:?}");
    }
    assert_eq!(split("Music; Jazz"), ["Jazz"]);
    assert_eq!(split("People & Blogs, Music"), Vec::<String>::new());
    for real in ["Comedy", "Other", "Music Hall", "World Music", "Unknown Pleasures"] {
      assert!(!is_placeholder(real), "{real}");
      assert_eq!(split(real), [real]);
    }
  }

  fn listed(raw: &str) -> Vec<String> {
    listed_genres(raw, &SongNames::default())
  }

  /// What the downloads of one library really held: a video's keywords, with a few genres among them.
  const KEYWORDS: &str = "Some Band, Some Album, Some Band live, deep house mix, deep house, dj set, summer mix 2015, \
    techno mix, Another Band, best of some band";

  #[test]
  fn a_song_is_listed_under_the_broad_genres_of_its_real_ones() {
    for (raw, want) in [
      ("Thrash Metal", &["Metal"][..]),
      ("Deep House; Techno; Jazz", &["House & Techno", "Jazz"]),
      ("Jazz, Ambient", &["Jazz", "Ambient"]),
      ("Electronic / Synthpop", &["Electronic", "Pop"]),
      ("17", &["Rock"]),
      ("(4)Eurodisco", &["Funk & Disco"]),
      ("hip hop", &["Hip-Hop"]),
      ("Hip-Hop/Rap", &["Hip-Hop"]),
      ("R&B/Soul", &["Soul & R&B"]),
      ("R&B", &["Soul & R&B"]),
      ("DnB", &["Drum & Bass and Dubstep"]),
      ("Folk, World, & Country", &["Folk"]),
      ("Singer/Songwriter", &["Singer-Songwriter"]),
      ("M\u{fa}sica Electr\u{f3}nica", &["Electronic"]),
      ("Electr\u{f3}nica", &["Electronic"]),
      // A tight slash: one name, or two names that are both known.
      ("Rock/Blues", &["Rock", "Blues"]),
      ("Pop/Funk", &["Pop", "Funk & Disco"]),
      ("Rock/Instrumental", &["Rock"]),
      ("Music; Jazz", &["Jazz"]),
      ("Instrumental; Jazz", &["Jazz"]),
    ] {
      assert_eq!(listed(raw), want, "{raw}");
    }
    for nothing in ["", "Music", "People & Blogs, Music", "Unknown", "n/a", " ; , "] {
      assert!(listed(nothing).is_empty(), "{nothing:?}");
    }
    // Whatever the tag says, only broad genres come out of a tag with several texts.
    for raw in [
      KEYWORDS,
      "Dungeon Swing; Moon Polka",
      "Dungeon Swing, Jazz",
      "Music; Dungeon Swing",
    ] {
      assert!(listed(raw).iter().all(|g| BROAD_GENRES.contains(&g.as_str())), "{raw}");
    }
  }

  #[test]
  fn text_that_is_no_genre_lists_a_song_under_nothing() {
    let song = SongNames {
      title: "Glass Rivers",
      artist: "Mira Velloux feat. Orrin Tal",
      album: "Slow Harbour",
    };
    for raw in [
      "dj set",
      "DJ Set",
      "techno mix",
      "deep house mix",
      "Deep House Mix 2015",
      "official video",
      "Remix",
      "Cover",
      "Other",
      "live",
      // The song's own names, however they are spelled.
      "Mira Velloux",
      "mira-velloux",
      "Orrin Tal",
      "Slow Harbour",
      "glass rivers",
      // A sentence, a hashtag, a number.
      "a very long text nobody would call the genre of a song",
      "one two three four five",
      "#synthwave",
      "2015",
      // Two or more texts, whatever they are.
      "Dungeon Swing, Moon Polka",
      "Some Band; Some Album",
      "Music, dj set",
    ] {
      assert!(listed_genres(raw, &song).is_empty(), "{raw}");
    }
    // The real genre among them still counts.
    assert_eq!(listed_genres(KEYWORDS, &song), ["House & Techno"]);
    assert_eq!(
      listed_genres("Mira Velloux, Slow Harbour, jazz, dj set", &song),
      ["Jazz"]
    );
  }

  #[test]
  fn a_genre_of_the_users_own_shows_under_its_name() {
    for own in [
      "Dungeon Swing",
      "moon polka",
      "80s",
      "Liscio romagnolo",
      "\u{6f14}\u{6b4c}\u{98a8}",
      // Real names without a broad genre.
      "Christmas Music",
      "Experimental",
      "Spoken Word",
    ] {
      assert_eq!(listed(own), [own]);
    }
    assert_eq!(listed("  Dungeon   Swing "), ["Dungeon Swing"]);
    // Said twice, it is still one text.
    assert_eq!(listed("Dungeon Swing; dungeon-swing"), ["Dungeon Swing"]);
  }

  /// The song of the lists below.
  const SONG: SongNames = SongNames {
    title: "Some Song",
    artist: "Some Band feat. Some Guest",
    album: "Some Album",
  };

  /// A DJ's mix: 17 texts, ten of them real names.
  const MIX: &str = "house, deep house, tech house, techno, minimal techno, trance, progressive house, electronica, \
    edm, dance, deep house mix, dj set, house mix 2019, Ibiza, Some Club, Some DJ, summer";

  #[test]
  fn a_list_of_keywords_is_told_from_genres() {
    for list in [
      KEYWORDS,
      MIX,
      "Some Band, Some Album, dj set",
      "Some Band; Some Album; dj set",
      "some-band, Some Guest, 2019",
      "Music, Some Band, Some Album, dj set",
      "Some Band, dj set, house, Ibiza",
      // Long, and one real genre at most.
      "a a, b b, c c, d d, e e, f f, house, h h, i i, j j",
    ] {
      assert!(is_keyword_list(&[list], &SONG), "{list}");
    }
    assert!(
      is_keyword_list(&["Some Band", "Some Album", "dj set"], &SONG),
      "a field for each"
    );
    // Somebody's own tags: they start with a real genre, or name several.
    for own in [
      "Jazz; Bebop; Hard Bop; Saxophone; Blue Note; 1957",
      "Electronic, Ambient, Berlin School, 1970s, Synth, Kosmische",
      "Opera; Aria; Verdi; La Traviata",
      "Classical; Piano; Solo Piano; Chopin; Nocturnes",
      "Flamenco; Guitarra; Andaluz; Paco de Lucia",
      "Hip-Hop; Italian; Underground; Roma",
      "Blues; Chicago; Harmonica; Electric",
      "Country; Outlaw; Texas; 1970s",
      "Live; Jazz; Blues; Some Band; dj set",
      "Jazz, Some Band, Some Album, dj set, Some Song",
    ] {
      assert!(!is_keyword_list(&[own], &SONG), "{own}");
      assert_eq!(genre_tag(&[own], &SONG), GenreTag::Real, "{own}");
    }
    for keep in [
      // Nothing says that they are of a video.
      "Some Band, Some Place, dj set",
      "moon polka, dungeon swing, rain waltz",
      "Italian; Canzone; Roma; 1978",
      "",
      "Music",
      "People & Blogs, Music, Entertainment, Education",
      "Rock",
      "Dungeon Swing",
      "Dungeon Swing; Moon Polka",
      "Dungeon Swing, Moon Polka, Jazz",
      "Deep House, Tech House, Leftfield, Broken Beat, Downtempo",
      "Rock; Blues; Jazz; Pop; Dungeon Swing; Moon Polka",
      "house, techno, trance, ambient, Some Band, Some Album, dj set",
      "house, techno, Some Band, Some Album, dj set",
      "Instrumental, Experimental, Noise",
      "Folk, World, & Country",
      "Rock/Blues, Pop/Funk, Jazz/Soul",
    ] {
      assert!(!is_keyword_list(&[keep], &SongNames::default()), "{keep}");
    }
    assert!(!is_keyword_list::<&str>(&[], &SONG));
  }

  /// The list of songs, a lookup and the clean-up agree: what is not listed can be looked up.
  #[test]
  fn a_song_under_no_genre_yet_never_has_a_real_one() {
    for raw in [
      "Other",
      "dj set",
      "Live",
      "Remix",
      "Cover",
      "Some Band",
      "some guest",
      "Some Album",
      "techno mix, deep house mix",
      "Some Place; dj set",
      "Dungeon Swing; Moon Polka",
      "Instrumental; Experimental",
      "2015",
      "#synthwave",
      "12",
    ] {
      assert!(listed_genres(raw, &SONG).is_empty(), "{raw}");
      assert_eq!(genre_tag(&[raw], &SONG), GenreTag::Unclear, "{raw}");
    }
    for raw in [
      "Rock",
      "Dungeon Swing",
      "Christmas Music",
      "drone, dji, aerial, 4k, nature",
      "Music; Jazz",
    ] {
      assert!(!listed_genres(raw, &SONG).is_empty(), "{raw}");
      assert_eq!(genre_tag(&[raw], &SONG), GenreTag::Real, "{raw}");
    }
  }

  #[test]
  fn what_counts_as_no_genre_yet() {
    use GenreTag::*;
    for (values, want) in [
      (&[][..], Missing),
      (&["", "  "], Missing),
      (&["Music"], Placeholder),
      (&["Music", "People & Blogs"], Placeholder),
      (&["People & Blogs, Music"], Placeholder),
      (&["n/a"], Placeholder),
      (&["-"], Placeholder),
      (&[KEYWORDS], Keywords),
      (&["Some Band", "Some Album", "dj set"], Keywords),
      (&["Misc"], Placeholder),
      (&["Rock"], Real),
      (&["17"], Real),
      (&["Music", "Rock"], Real),
      (&["Music; Rock"], Real),
      (&["Rock", "Jazz"], Real),
      (&["Christmas Music"], Real),
      // May be the user's own, so it stays.
      (&["Dungeon Swing"], Real),
      (&["Dungeon Swing", "Moon Polka"], Unclear),
      (&["dj set"], Unclear),
      (&["Other"], Unclear),
    ] {
      assert_eq!(genre_tag(values, &SONG), want, "{values:?}");
    }
    for c in VIDEO_CATEGORIES {
      assert_eq!(genre_tag(&[c], &SONG), Placeholder, "{c}");
    }
    for b in BROAD_GENRES {
      assert_eq!(genre_tag(&[b], &SONG), Real, "{b}");
    }
  }

  /// The other names the app's search knows a broad genre by belong to it in the table.
  #[test]
  fn the_search_knows_the_tables_names() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src/lib/genre-words.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let words: std::collections::BTreeMap<String, Vec<String>> = serde_json::from_str(&text).unwrap();
    assert!(words.keys().map(String::as_str).eq({
      let mut all = BROAD_GENRES;
      all.sort_unstable();
      all
    }));
    for (broad, names) in &words {
      for name in names {
        let is = known_genre(name).and_then(|g| g.broad);
        assert_eq!(is, Some(broad.as_str()), "{name}");
      }
    }
  }

  /// `app/src/lib/genres.ts` joins the names this module gives by the same rule.
  #[test]
  fn the_ui_joins_names_by_the_same_rule() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/screenshot/genre-keys.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let vectors: serde_json::Value = serde_json::from_str(&text).unwrap();
    let keys = vectors["keys"].as_array().unwrap();
    assert!(keys.len() >= 10);
    for k in keys {
      let (name, key) = (k[0].as_str().unwrap(), k[1].as_str().unwrap());
      assert_eq!(
        genre_name(name),
        name,
        "the UI only ever sees names as this module writes them"
      );
      assert_eq!(genre_key(name), key, "{name}");
    }
  }
}
