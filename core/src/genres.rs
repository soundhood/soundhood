//! Genre text: the one place that says what a genre tag holds.
//!
//! [`split_genres`] turns the text of a tag into the genres a song is listed under, [`genre_key`] says
//! when two spellings are one genre, and [`is_placeholder`] which texts are no genre at all. The song
//! lists, the clean-up and everything later that reads or proposes genres ask here, so they agree. No
//! file is ever changed from here: a tag keeps its own text.

use crate::index::artists::fold_name;
use lofty::id3::v1::GENRES;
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
const NO_GENRE: [&str; 4] = ["Unknown", "<unknown>", "n/a", "None"];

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
/// names none, or only placeholders.
///
/// `;` and NUL separate the values of a tag; inside one, `,` and a `/` with spaces around it separate
/// genres. A tight `/` ("Hip-Hop/Rap", "Singer/Songwriter") and `&` are part of a name, and a value
/// with a piece that starts with `&` ("Folk, World, & Country") is one genre. ID3 numeric codes ("17",
/// "(17)", "(4)Eurodisco") become their names.
pub fn split_genres(raw: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut seen = HashSet::new();
  for value in raw.split([';', '\0']) {
    let (codes, text) = leading_codes(value.trim());
    for piece in codes.into_iter().chain(pieces(text)) {
      // A piece without a letter or a digit ("-") names nothing either.
      if is_placeholder(piece) || !piece.chars().any(char::is_alphanumeric) {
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

/// How one genre is written in the app: a numeric code as its name, a known other spelling as the
/// genre it is, anything else as the tag has it (runs of spaces as one). Two names with the same
/// [`genre_key`] may still differ in case, spaces and hyphens.
pub fn genre_name(genre: &str) -> String {
  let genre = code_name(genre.trim()).unwrap_or(genre);
  match alias(&fold(genre)) {
    Some(name) => name.to_string(),
    None => genre.split_whitespace().collect::<Vec<_>>().join(" "),
  }
}

/// The matching form of one genre: two spellings are one genre when their keys are equal. Case,
/// accents, spaces and hyphens do not count, and known other spellings share the key of the genre
/// they are.
pub fn genre_key(genre: &str) -> String {
  let key = fold(code_name(genre.trim()).unwrap_or(genre));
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
      n.parse::<usize>().ok().and_then(|i| GENRES.get(i).copied())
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
  let mut out = Vec::new();
  let mut from = 0;
  for (i, c) in value.char_indices() {
    let apart = match c {
      ',' => true,
      '/' => value[..i].ends_with(char::is_whitespace) && value[i + 1..].starts_with(char::is_whitespace),
      _ => false,
    };
    if apart {
      out.push(value[from..i].trim());
      from = i + 1;
    }
  }
  out.push(value[from..].trim());
  if out.iter().any(|p| p.starts_with('&')) {
    return vec![value.trim()];
  }
  out.retain(|p| !p.is_empty());
  out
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

  #[test]
  fn placeholders_are_no_genre() {
    for c in VIDEO_CATEGORIES {
      assert!(is_video_category(c) && is_placeholder(c), "{c}");
      assert!(split(&format!(" {} ", c.to_lowercase())).is_empty(), "{c}");
    }
    for p in ["", " ", "Unknown", "unknown", "<unknown>", "N/A", "none"] {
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
