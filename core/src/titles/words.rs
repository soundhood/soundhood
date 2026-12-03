//! The words a video's title has and a song's title has not, and where a title can be cut.
//! Word lists are spelled the way `text::fold` writes them: lower case, no accents.

use crate::text::{brackets, classify, fold, is_dash, Extra, Place, PAIRS};

/// "Official" in the languages channels write it in.
#[rustfmt::skip]
const OFFICIAL: &[&str] = &[
  "official", "oficial", "officiel", "officielle", "offiziell", "offizielles", "offizieller", "ufficiale",
];
/// What such a title says it is.
#[rustfmt::skip]
const THING: &[&str] = &[
  "video", "videoclip", "musikvideo", "clip", "audio", "lyric", "lyrics", "letra", "letras", "paroles", "testo",
  "visualizer", "visualiser", "visualizador", "mv",
];
/// How good the picture is.
const PICTURE: &[&str] = &["hd", "hq", "uhd", "4k", "8k", "1080p", "720p", "2160p", "1440p"];
/// Words that mean nothing alone, but may stand beside the others.
#[rustfmt::skip]
const BESIDE: &[&str] = &[
  "music", "musik", "archive", "vevo", "with", "con", "avec", "mit", "and", "in", "the", "high", "quality", "only",
  "on", "screen", "color", "coded", "60fps",
];
/// Words that are one thing only, so that they need no other beside them.
const PLAIN: &[&str] = &["videoclip", "musikvideo"];
/// "Not an Official Video" and "Her First Lyric Video" are sentences: such words never follow one of these.
#[rustfmt::skip]
const ARTICLES: &[&str] = &[
  "a", "an", "the", "this", "that", "my", "your", "our", "no", "not", "her", "his", "their", "its", "first", "last",
  "best", "new", "another", "every", "any", "only",
];
/// "(In the Video)", "(The Audio)": words that start so can be the title's own.
const LEADS: &[&str] = &["in", "on", "the", "and"];
/// Neither do the doubtful ones ("Love in HD").
const JOINS: &[&str] = &[
  "in", "to", "for", "and", "or", "of", "on", "by", "is", "with", "from", "like", "one",
];

pub(super) fn folded(s: &str) -> Vec<String> {
  fold(s).split(' ').filter(|w| !w.is_empty()).map(String::from).collect()
}

fn any(words: &[String], list: &[&str]) -> bool {
  words.iter().any(|w| list.contains(&w.as_str()))
}

/// How surely a text is only about the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Video {
  No,
  /// It can be the title's own also in brackets ("In the Video").
  Doubt,
  /// In brackets it is, where a video is behind it; on its own it can be a song's title ("Audio").
  Maybe,
  /// "Official Video", "Lyric Video", "Official Audio HD".
  Sure,
}

pub(super) fn video(text: &str) -> Video {
  video_words(&folded(text))
}

fn video_words(words: &[String]) -> Video {
  // "M/V".
  let mv = words.windows(2).any(|w| w[0] == "m" && w[1] == "v");
  let lists = [OFFICIAL, THING, PICTURE, BESIDE];
  // "Official Video Version".
  let version = |i: usize| i > 0 && words[i] == "version" && matches!(words[i - 1].as_str(), "video" | "audio");
  let known = |i: usize| {
    let w = words[i].as_str();
    lists.iter().any(|l| l.contains(&w)) || (mv && (w == "m" || w == "v")) || (version(i) && any(words, OFFICIAL))
  };
  let thing = mv || any(words, THING);
  let all = (0..words.len()).all(known);
  if words.is_empty() || !all || !(thing || any(words, OFFICIAL) || any(words, PICTURE)) {
    return Video::No;
  }
  if LEADS.contains(&words[0].as_str()) {
    return Video::Doubt;
  }
  let lyric = any(words, &["lyric", "lyrics"]) && any(words, &["video"]);
  let named = any(words, OFFICIAL) || any(words, PICTURE) || any(words, &["music", "musik"]);
  if thing && (named || lyric || any(words, PLAIN)) {
    Video::Sure
  } else {
    Video::Maybe
  }
}

/// Words that name a version, an edition or a guest: what follows a title, never a title of its own.
pub(super) fn is_version(text: &str) -> bool {
  !fold(text).is_empty() && classify(text, Place::Tail) != Extra::Unknown
}

/// "Part 2", "Pt. 1", "Vol. III", "No. 5", "Act II".
pub(super) fn is_part(text: &str) -> bool {
  let w = folded(text);
  w.len() == 2 && PARTS.contains(&w[0].as_str()) && is_number(&w[1])
}

const PARTS: &[&str] = &[
  "part", "pt", "vol", "volume", "no", "act", "chapter", "episode", "ep", "teil", "parte",
];

fn is_number(w: &str) -> bool {
  let roman = !w.is_empty() && w.len() < 5 && w.bytes().all(|c| matches!(c, b'i' | b'v' | b'x'));
  roman || (!w.is_empty() && w.bytes().all(|c| c.is_ascii_digit()))
}

/// A year and nothing else: a version of the song, or a song of that name.
pub(super) fn is_year(text: &str) -> bool {
  let t = text.trim();
  t.len() == 4 && t.bytes().all(|c| c.is_ascii_digit()) && (t.starts_with("19") || t.starts_with("20"))
}

/// One part of a title between two separators.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece<'a> {
  pub text: &'a str,
  /// What stands before it; a dash for the first.
  pub sep: Sep,
  /// Where the text starts and ends in the title.
  at: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sep {
  Dash,
  /// "|", its wide form, "//" and the dots some channels use.
  Bar,
}

/// What texts are quoted with.
#[rustfmt::skip]
pub(super) const QUOTES: &[(char, char)] = &[
  ('"', '"'), ('\u{201c}', '\u{201d}'), ('\u{201e}', '\u{201c}'), ('\u{201d}', '\u{201d}'), ('\u{ab}', '\u{bb}'),
  ('\u{2018}', '\u{2019}'), ('\u{300c}', '\u{300d}'), ('\u{300e}', '\u{300f}'), ('\u{ff02}', '\u{ff02}'),
];

/// For every opening bracket, and for every quote that starts a word and has one that ends a word, where it closes.
fn closings(chars: &[char]) -> Vec<Option<usize>> {
  let mut out = brackets(chars);
  let text = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphanumeric());
  for (i, c) in chars.iter().enumerate().filter(|(i, _)| !text(i.checked_sub(1))) {
    let ends = |j: &usize| QUOTES.contains(&(*c, chars[*j])) && !text(Some(j + 1));
    if QUOTES.iter().any(|q| q.0 == *c) && text(Some(i + 1)) {
      out[i] = (i + 2..chars.len()).find(ends);
    }
  }
  out
}

/// Every bracket and every plain quote has its partner.
pub(super) fn is_whole(text: &str) -> bool {
  let chars: Vec<char> = text.chars().collect();
  let closing = brackets(&chars);
  let count = |c: char| chars.iter().filter(|x| **x == c).count();
  let open = |i: usize| PAIRS.iter().any(|p| p.0 == chars[i]);
  let closed: usize = PAIRS.iter().map(|p| count(p.1)).sum();
  let pairs = (0..chars.len()).filter(|&i| open(i)).all(|i| closing[i].is_some());
  pairs && closed == closing.iter().flatten().count() && count('"') % 2 == 0 && count('\u{ff02}') % 2 == 0
}

/// The title cut at every dash with spaces around it and every bar, never inside brackets or quotes. Parts without text
/// are left out.
pub(super) fn pieces(title: &str) -> Vec<Piece<'_>> {
  let chars: Vec<(usize, char)> = title.char_indices().collect();
  let plain: Vec<char> = chars.iter().map(|c| c.1).collect();
  let closing = closings(&plain);
  let is = |i: Option<usize>, test: &dyn Fn(char) -> bool| i.and_then(|i| plain.get(i)).is_some_and(|c| test(*c));
  let at = |i: usize| chars.get(i).map_or(title.len(), |c| c.0);
  let mut out = Vec::new();
  let (mut from, mut sep, mut i) = (0, Sep::Dash, 0);
  let mut take = |from: usize, to: usize, sep: Sep| {
    let raw = &title[from..to];
    let start = from + (raw.len() - raw.trim_start().len());
    let text = raw.trim();
    if !text.is_empty() {
      out.push(Piece {
        text,
        sep,
        at: (start, start + text.len()),
      });
    }
  };
  while i < plain.len() {
    if let Some(end) = closing[i] {
      i = end + 1;
      continue;
    }
    let spaced = |end: usize| is(i.checked_sub(1), &char::is_whitespace) && is(Some(end), &char::is_whitespace);
    let run = |test: &dyn Fn(char) -> bool| i + plain[i..].iter().take_while(|c| test(**c)).count();
    let found = match plain[i] {
      c if is_dash(c) => Some((Sep::Dash, run(&is_dash))).filter(|(_, end)| spaced(*end)),
      c if is_bar(c) => Some((Sep::Bar, run(&is_bar))),
      '/' => Some((Sep::Bar, run(&|c| c == '/'))).filter(|(_, end)| end - i == 2 && spaced(*end)),
      '\u{b7}' | '\u{2022}' => Some((Sep::Bar, i + 1)).filter(|(_, end)| spaced(*end)),
      _ => None,
    };
    match found {
      Some((kind, end)) => {
        take(from, at(i), sep);
        (from, sep, i) = (at(end), kind, end);
      }
      None => i += 1,
    }
  }
  take(from, title.len(), sep);
  out
}

fn is_bar(c: char) -> bool {
  matches!(c, '|' | '\u{ff5c}' | '\u{a6}' | '\u{2502}')
}

/// Neighbouring pieces of `title` as they stand there.
pub(super) fn span<'a>(title: &'a str, pieces: &[Piece<'a>]) -> &'a str {
  match (pieces.first(), pieces.last()) {
    (Some(a), Some(b)) => &title[a.at.0..b.at.1],
    _ => "",
  }
}

/// What [`without_video_words`] may take.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
  /// A video is behind the song, so one word in brackets is about it.
  pub link: bool,
  /// Also the words that can be a song's title.
  pub doubtful: bool,
}

/// `title` without the words about the video: brackets that hold nothing else, parts after a dash or a bar, and
/// "Official Video" at the end. `keeps` says whether what is left may be the title.
pub(super) fn without_video_words(title: &str, cut: Cut, keeps: &dyn Fn(&str) -> bool) -> String {
  let mut text = title.trim().to_string();
  loop {
    let next = [
      without_bracket(&text, cut),
      without_part(&text, cut.doubtful),
      without_end(&text, cut.doubtful),
    ];
    match next.into_iter().flatten().find(|left| keeps(left)) {
      Some(left) => text = left,
      None => return text,
    }
  }
}

/// Separators a cut leaves behind at the ends.
fn trimmed(s: &str) -> &str {
  s.trim_matches(|c: char| c.is_whitespace() || is_dash(c) || is_bar(c) || matches!(c, ',' | ':' | '/' | '\u{b7}'))
}

/// A bracket that is only about the video, with those right beside it ("(Official Video) [4K]").
fn without_bracket(title: &str, cut: Cut) -> Option<String> {
  let chars: Vec<char> = title.chars().collect();
  let closing = brackets(&chars);
  let level = |from: usize, to: usize| video(&chars[from + 1..to].iter().collect::<String>());
  // The bracket right behind the one that ends at `end`, when it is about the video too.
  let beside = |end: usize| {
    let space = chars[end + 1..].iter().take_while(|c| c.is_whitespace()).count();
    let from = end + 1 + space;
    let to = closing.get(from).copied().flatten()?;
    Some((to, level(from, to))).filter(|(_, found)| *found >= Video::Maybe)
  };
  let mut i = 0;
  while i < chars.len() {
    let Some(mut end) = closing[i] else {
      i += 1;
      continue;
    };
    let first = level(i, end);
    let mut sure = first == Video::Sure;
    if first >= Video::Maybe {
      while let Some((to, found)) = beside(end) {
        sure |= found == Video::Sure;
        end = to;
      }
    }
    let taken = match first {
      Video::No => false,
      Video::Doubt => cut.doubtful,
      Video::Maybe | Video::Sure => sure || cut.link,
    };
    if taken {
      let head: String = chars[..i].iter().collect();
      let tail: String = chars[end + 1..].iter().collect();
      let (head, tail) = (head.trim_end(), tail.trim_start());
      let space = if head.is_empty() || tail.is_empty() { "" } else { " " };
      // Only what the bracket leaves hanging goes: a dash at the end of a title can be its own.
      let left = format!("{head}{space}{tail}");
      let left = if tail.is_empty() || head.is_empty() {
        trimmed(&left)
      } else {
        left.trim()
      };
      return Some(left.to_string());
    }
    i = end + 1;
  }
  None
}

/// A part after a dash or a bar that is only about the video, with those right after it ("Official Video - HD"); of a
/// title of several parts the first stays.
fn without_part(title: &str, doubtful: bool) -> Option<String> {
  let all = pieces(title);
  let at = (1..all.len()).rev().find(|&i| match video(all[i].text) {
    Video::Sure => true,
    Video::Maybe => doubtful && all[i].sep == Sep::Bar,
    Video::Doubt => doubtful,
    Video::No => false,
  })?;
  let sure = video(all[at].text) == Video::Sure;
  let more = all[at + 1..]
    .iter()
    .take_while(|p| sure && video(p.text) >= Video::Maybe)
    .count();
  let (head, tail) = (span(title, &all[..at]), &all[at + 1 + more..]);
  Some(match tail {
    [] => head.to_string(),
    [next, ..] if next.sep == Sep::Bar => format!("{head} | {}", span(title, tail)),
    _ => format!("{head} - {}", span(title, tail)),
  })
}

/// "Song Official Video": an end of only such words, with nothing between them and the title. Surely one that starts
/// with "Official" or is a lyric video; the words in front of that can be the title's own.
fn without_end(title: &str, doubtful: bool) -> Option<String> {
  let mut starts: Vec<usize> = Vec::new();
  let mut space = true;
  for (i, c) in title.char_indices() {
    if space && !c.is_whitespace() {
      starts.push(i);
    }
    space = c.is_whitespace();
  }
  let sure = |end: &[String]| {
    let starts = |list: &[&str]| end.first().is_some_and(|w| list.contains(&w.as_str()));
    let lyric = starts(&["lyric", "lyrics"]) && end.get(1).is_some_and(|w| w == "video");
    any(end, THING) && (starts(OFFICIAL) || lyric)
  };
  // "music video", "with lyrics", "HD" at the end can be a title's own words.
  let maybe = |end: &[String]| {
    let leads = end.first().is_some_and(|w| LEADS.contains(&w.as_str()));
    !leads && (end.len() > 1 || any(end, &["lyrics"]) || any(end, PICTURE))
  };
  let mut ends = starts
    .iter()
    .copied()
    .skip(1)
    .filter(|&i| video(&title[i..]) >= Video::Maybe);
  let at = ends.find(|&i| {
    let end = folded(&title[i..]);
    sure(&end) || (doubtful && maybe(&end))
  })?;
  let head = trimmed(&title[..at]);
  let before = folded(head).pop().unwrap_or_default();
  let joined = ARTICLES.contains(&before.as_str()) || (doubtful && JOINS.contains(&before.as_str()));
  (!head.is_empty() && !joined).then(|| head.to_string())
}

/// "Live", "2015 Remaster", "Radio Edit": nothing but words about a version.
pub(super) fn only_version_words(text: &str) -> bool {
  let w = folded(text);
  let number = |w: &String| w.bytes().all(|c| c.is_ascii_digit());
  any(&w, VERSION) && w.iter().all(|w| VERSION.contains(&w.as_str()) || number(w))
}

#[rustfmt::skip]
const VERSION: &[&str] = &[
  "live", "acoustic", "unplugged", "remix", "remixed", "rmx", "mix", "demo", "instrumental", "karaoke", "edit", "version",
  "remaster", "remastered", "radio", "extended", "original", "single", "album", "mono", "stereo", "session", "the", "cover",
];

/// `text` without its brackets; a text that is all in brackets, without the signs.
fn outside(text: &str) -> String {
  let chars: Vec<char> = text.chars().collect();
  let closing = brackets(&chars);
  let mut out = String::new();
  let mut i = 0;
  while i < chars.len() {
    match closing[i] {
      Some(end) => i = end + 1,
      None => {
        out.push(chars[i]);
        i += 1;
      }
    }
  }
  match out.chars().any(char::is_alphanumeric) {
    true => out,
    false => text.to_string(),
  }
}

/// It may only say which version of a song this is. Wider than [`is_version`], because "Band - Reimagined" can be a
/// version of the song named after the band: such a text is never surely a title. What stands in brackets behind a
/// title does not count ("Glass (Club Mix)").
pub(super) fn may_be_version(text: &str) -> bool {
  let base = outside(text);
  let w = folded(&base);
  let has = |list: &[&str]| any(&w, list);
  let (first, last) = match (w.first(), w.last()) {
    (Some(first), Some(last)) => (first.as_str(), last.as_str()),
    _ => return false,
  };
  let second = w.get(1).map(String::as_str).unwrap_or_default();
  let pair = |a: &str, b: &str| w.windows(2).any(|p| p[0] == a && p[1] == b);
  let number = |t: &str| t.bytes().all(|c| c.is_ascii_digit()) || NUMBERS.contains(&t);
  let only = w.iter().all(|w| SAYS_VERSION.contains(&w.as_str()) || number(w));
  let named = only && w.iter().any(|w| !FILLERS.contains(&w.as_str()) && !number(w));
  // "Langversion", but not "Conversion".
  let joined = |w: &String| w.ends_with("version") && w.len() > "conversion".len();
  let says = |w: &String| w.starts_with("version") || joined(w) || w.starts_with("remaster");
  let foreign = |w: &String| OTHER_SCRIPTS.iter().any(|o| w.starts_with(&fold(o)));
  let from =
    first == "from" && (base.contains(is_quote) || w.iter().skip(1).take(2).any(|w| SOURCES.contains(&w.as_str())));
  named
    || from
    || has(VERSION_ANYWHERE)
    || w.iter().any(|w| says(w) || foreign(w))
    || VERSION_ENDS.contains(&last)
    || (w.len() < 3 && matches!(last, "take" | "takes" | "cut"))
    || (second == "by" && MADE_BY.contains(&first))
    || (matches!(first, "take" | "mix" | "remix") && w.len() > 1 && number(second))
    || (first == "music" && second == "from")
    || pair("duet", "with")
    || base.trim_start().starts_with("with ")
    || ["public", "concert", "vivo"].iter().any(|p| pair("en", p))
    || PARTS_OF_ALBUMS.contains(&w.join(" ").as_str())
}

fn is_quote(c: char) -> bool {
  QUOTES.iter().any(|q| q.0 == c)
}

const NUMBERS: &[&str] = &["one", "two", "three", "four", "five", "ii", "iii", "iv"];
/// Words that no title has for its own sake.
#[rustfmt::skip]
const VERSION_ANYWHERE: &[&str] = &[
  "remix", "remixes", "remixed", "rmx", "reimagined", "rerecorded", "rerecording", "recorded", "edition", "bonus",
  "outtake", "outtakes", "unplugged", "directo", "akustik", "akustisch", "soundtrack", "karaoke", "instrumental",
  "acapella", "megamix", "unreleased", "binaural", "atmos",
];
/// Words that name a version where they come last ("Club Mix", "In Concert").
#[rustfmt::skip]
const VERSION_ENDS: &[&str] = &[
  "mix", "mixes", "edit", "live", "acoustic", "acustico", "acustica", "acoustique", "vivo", "demo", "demos", "session",
  "sessions", "dub", "rework", "bootleg", "mashup", "flip", "cover", "reprise", "medley", "recording", "recordings",
  "concert", "stripped", "remake", "revisited", "mono", "stereo", "singles",
];
/// Texts that are a song's name as often as a word about one.
#[rustfmt::skip]
const PARTS_OF_ALBUMS: &[&str] = &[
  "intro", "outro", "interlude", "skit", "prelude", "overture", "finale", "epilogue", "prologue", "coda", "on air",
  "b side", "short", "long",
];
/// "Remixed by Somebody".
#[rustfmt::skip]
const MADE_BY: &[&str] = &[
  "remix", "remixed", "mix", "mixed", "edit", "edited", "dub", "produced", "prod", "recorded", "performed", "played",
  "sung", "arranged", "covered", "cover", "version", "rework", "reworked",
];
/// What a version can be from.
#[rustfmt::skip]
const SOURCES: &[&str] = &["film", "movie", "motion", "vault", "album", "series", "soundtrack", "original", "ep", "lp"];
/// A text of nothing but these says which version it is.
#[rustfmt::skip]
const SAYS_VERSION: &[&str] = &[
  "live", "acoustic", "mix", "demo", "edit", "radio", "extended", "original", "single", "album", "mono", "stereo",
  "session", "cover", "the", "in", "official", "video", "audio", "music", "lyric", "clip", "hd", "hq", "4k", "8d", "8",
  "bit", "studio", "club", "dance", "vocal", "vocals", "only", "solo", "duet", "piano", "guitar", "strings", "string",
  "quartet", "orchestral", "symphonic", "lullaby", "choir", "short", "long", "full", "length", "rpm", "dolby",
  "surround", "slowed", "down", "sped", "up", "reverb", "spanish", "espanol", "english", "explicit", "clean",
  "uncensored", "alternate", "alternative", "early", "late", "rough", "home", "draft", "sketch", "tribute", "backing",
  "stripped", "beats", "track", "main", "theme", "title", "titles", "end", "opening", "ending", "credits", "commentary", "side",
  "b", "work", "progress", "version", "tour", "deluxe", "film",
];
/// Of those, the ones that say nothing alone.
#[rustfmt::skip]
const FILLERS: &[&str] = &[
  "the", "in", "only", "up", "down", "music", "b", "8", "late", "early", "home", "end", "side", "main", "long", "short",
];
/// Live, remix, karaoke, acoustic, version, cover and the like in other scripts.
#[rustfmt::skip]
const OTHER_SCRIPTS: &[&str] = &[
  "\u{30e9}\u{30a4}\u{30d6}", "\u{30e9}\u{30a4}\u{30f4}", "\u{30ea}\u{30df}\u{30c3}\u{30af}\u{30b9}",
  "\u{30ab}\u{30e9}\u{30aa}\u{30b1}", "\u{30a2}\u{30b3}\u{30fc}\u{30b9}\u{30c6}\u{30a3}\u{30c3}\u{30af}",
  "\u{30ea}\u{30de}\u{30b9}\u{30bf}\u{30fc}", "\u{30d0}\u{30fc}\u{30b8}\u{30e7}\u{30f3}",
  "\u{30f4}\u{30a1}\u{30fc}\u{30b8}\u{30e7}\u{30f3}", "\u{30ab}\u{30d0}\u{30fc}", "\u{30c7}\u{30e2}",
  "\u{b77c}\u{c774}\u{be0c}", "\u{b9ac}\u{bbf9}\u{c2a4}", "\u{bc84}\u{c804}", "\u{cee4}\u{bc84}",
  "\u{73b0}\u{573a}", "\u{73fe}\u{5834}", "\u{4f34}\u{594f}", "\u{7ffb}\u{5531}", "\u{6df7}\u{97f3}",
  "\u{440}\u{435}\u{43c}\u{438}\u{43a}\u{441}", "\u{43b}\u{430}\u{439}\u{432}",
  "\u{430}\u{43a}\u{443}\u{441}\u{442}\u{438}\u{43a}", "\u{430}\u{43a}\u{443}\u{441}\u{442}\u{438}\u{447}",
  "\u{43a}\u{43e}\u{43d}\u{446}\u{435}\u{440}\u{442}", "\u{432}\u{435}\u{440}\u{441}\u{438}\u{44f}",
  "\u{43a}\u{430}\u{432}\u{435}\u{440}", "\u{43a}\u{430}\u{440}\u{430}\u{43e}\u{43a}\u{435}",
  "\u{440}\u{435}\u{43c}\u{430}\u{441}\u{442}\u{435}\u{440}", "\u{436}\u{438}\u{432}\u{43e}\u{439}",
  "\u{438}\u{43d}\u{441}\u{442}\u{440}\u{443}\u{43c}\u{435}\u{43d}\u{442}\u{430}\u{43b}",
];

/// `song` is a song's name and nothing that says whose recording it is: the only brackets are guests, "Live (at ...)"
/// and a remaster, and no word outside them names a maker, an instrument, a collection or a year.
pub(super) fn is_plain_song(song: &str) -> bool {
  let chars: Vec<char> = song.chars().collect();
  let closing = brackets(&chars);
  let mut i = 0;
  while i < chars.len() {
    let Some(end) = closing[i] else {
      i += 1;
      continue;
    };
    if !is_plain_extra(&chars[i + 1..end].iter().collect::<String>()) {
      return false;
    }
    i = end + 1;
  }
  let base = outside(song);
  let w = folded(&base);
  let signs = base.contains(['~', '/', '+', '*', ':', '|']);
  let year = w.iter().any(|w| is_year(w));
  !signs && !year && !any(&w, NOT_PLAIN) && !may_be_version(song)
}

fn is_plain_extra(inside: &str) -> bool {
  let w = folded(inside);
  let first = w.first().map(String::as_str).unwrap_or_default();
  let second = w.get(1).map(String::as_str).unwrap_or_default();
  let live = first == "live" && (w.len() == 1 || matches!(second, "at" | "in" | "from" | "on"));
  let remaster = w.iter().any(|w| w.starts_with("remaster"));
  let edition = |w: &String| matches!(w.as_str(), "digital" | "digitally" | "version" | "edition") || is_year(w);
  let only = w.iter().all(|w| w.starts_with("remaster") || edition(w));
  let guest = w.len() > 1 && matches!(first, "feat" | "ft" | "featuring");
  guest || (live && !any(&w, NOT_PLAIN)) || (remaster && only)
}

/// Words in a title that make somebody else's recording of it possible, or no song at all.
#[rustfmt::skip]
const NOT_PLAIN: &[&str] = &[
  "by", "x", "cover", "version", "arr", "arranged", "performed", "piano", "guitar", "violin", "ukulele", "drum", "drums",
  "bass", "saxophone", "espanol", "ingles", "lofi", "beat", "beats", "explained", "chords", "ringtone", "songs",
  "collection", "greatest", "unboxing", "sample", "making", "scenes", "desk", "sounds", "show", "ost", "solo",
];

/// "Nightly Lyrics", "Harbour Records": a name only a channel has, never a singer.
pub(super) fn is_uploader(name: &str) -> bool {
  let w = folded(name);
  w.len() > 1 && w.last().is_some_and(|last| UPLOADERS.contains(&last.as_str()))
}

const UPLOADERS: &[&str] = &[
  "lyric",
  "lyrics",
  "records",
  "recordings",
  "tv",
  "channel",
  "video",
  "videos",
  "uploads",
  "fans",
];

/// Titles of what is no single song, so that nothing is said about it: mixes, concerts, podcasts and the like. Read
/// from the title without its versions ("Original Mix" names one song).
pub(super) fn is_no_song(base: &str) -> bool {
  let w = folded(base);
  let text = format!(" {} ", w.join(" "));
  any(&w, NO_SONG)
    || NO_SONG_PHRASES.iter().any(|p| text.contains(&format!(" {p} ")))
    || w
      .windows(2)
      .any(|p| PARTS.contains(&p[0].as_str()) && p[0] != "no" && is_number(&p[1]))
}

#[rustfmt::skip]
const NO_SONG: &[&str] = &[
  "mix", "mixes", "mixtape", "megamix", "podcast", "episode", "concert", "concierto", "concerto", "konzert", "interview",
  "reaction", "tutorial", "lesson", "trailer", "teaser", "karaoke", "compilation", "playlist", "gameplay", "documentary",
  "asmr", "hours", "cover", "covers", "tribute", "mashup", "medley", "vs", "versus", "nightcore", "slowed", "shorts",
  "soundtrack", "ost", "hits", "discography", "review", "playthrough", "unboxing", "livestream",
];
#[rustfmt::skip]
const NO_SONG_PHRASES: &[&str] = &[
  "dj set", "live set", "full set", "boiler room", "full album", "full ep", "radio show", "live at", "live in",
  "live from", "live on", "live session", "best of", "greatest hits", "top 10", "top 50", "top 100", "1 hour",
  "one hour", "sped up", "bass boosted", "type beat", "press conference", "full show", "live stream", "full concert",
];

/// A classical work: "Sonata No. 14", "Op. 27", "BWV 1", "in D minor".
pub(super) fn is_work(text: &str) -> bool {
  let w = folded(text);
  let pair = |test: &dyn Fn(&str, &str) -> bool| w.windows(2).any(|p| test(&p[0], &p[1]));
  pair(&|a, b| CATALOGUE.contains(&a) && b.starts_with(|c: char| c.is_ascii_digit()))
    || pair(&|a, b| {
      a.len() == 1 && "abcdefgh".contains(a) && matches!(b, "major" | "minor" | "flat" | "sharp" | "dur" | "moll")
    })
    || (any(&w, FORMS) && pair(&|a, b| matches!(a, "no" | "nr" | "n") && is_number(b)))
}

const CATALOGUE: &[&str] = &["op", "opus", "bwv", "kv", "k", "rv", "hwv", "hob", "woo"];
#[rustfmt::skip]
const FORMS: &[&str] = &[
  "symphony", "sonata", "concerto", "nocturne", "prelude", "etude", "suite", "quartet", "quintet", "trio", "waltz",
  "ballade", "mazurka", "polonaise", "fugue", "toccata", "partita", "rhapsody", "mass", "requiem", "variations",
  "sinfonia", "sinfonie", "impromptu", "scherzo", "dance", "gymnopedie", "gnossienne",
];

/// A composer of classical music by the last name: "Composer - Work" is how such titles are written.
pub(super) fn is_composer(name: &str) -> bool {
  let w = folded(name);
  w.len() <= 4 && w.last().is_some_and(|last| COMPOSERS.contains(&last.as_str()))
}

#[rustfmt::skip]
const COMPOSERS: &[&str] = &[
  "albinoni", "bach", "bartok", "beethoven", "berlioz", "bizet", "brahms", "bruckner", "chopin", "corelli", "debussy",
  "dvorak", "elgar", "faure", "grieg", "handel", "haydn", "holst", "liszt", "mahler", "mendelssohn", "monteverdi",
  "mozart", "mussorgsky", "offenbach", "pachelbel", "paganini", "prokofiev", "puccini", "purcell", "rachmaninoff",
  "rachmaninov", "ravel", "rossini", "satie", "scarlatti", "schubert", "schumann", "scriabin", "shostakovich",
  "sibelius", "smetana", "strauss", "stravinsky", "tchaikovsky", "telemann", "verdi", "vivaldi", "wagner",
];
