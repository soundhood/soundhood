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
/// "Not an Official Video" is a sentence: such words never follow one of these.
const ARTICLES: &[&str] = &["a", "an", "the", "this", "that", "my", "your", "our", "no", "not"];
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
  /// In brackets it is; on its own it can be a song's title ("Audio").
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
  let known = |w: &String| lists.iter().any(|l| l.contains(&w.as_str())) || (mv && (w == "m" || w == "v"));
  let thing = mv || any(words, THING);
  if words.is_empty() || !words.iter().all(known) || !(thing || any(words, OFFICIAL) || any(words, PICTURE)) {
    return Video::No;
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

/// `title` without the words about the video: brackets that hold nothing else, parts after a dash or a bar, and
/// "Official Video" at the end. `doubtful` takes the words too that can be a song's title. `keeps` says whether what
/// is left may be the title.
pub(super) fn without_video_words(title: &str, doubtful: bool, keeps: &dyn Fn(&str) -> bool) -> String {
  let mut text = title.trim().to_string();
  loop {
    let next = [
      without_bracket(&text),
      without_part(&text, doubtful),
      without_end(&text, doubtful),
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

fn without_bracket(title: &str) -> Option<String> {
  let chars: Vec<char> = title.chars().collect();
  let closing = brackets(&chars);
  let mut i = 0;
  while i < chars.len() {
    let Some(end) = closing[i] else {
      i += 1;
      continue;
    };
    let inside: String = chars[i + 1..end].iter().collect();
    if video(&inside) != Video::No {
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

/// A part after a dash or a bar that is only about the video; of a title of several parts the first stays.
fn without_part(title: &str, doubtful: bool) -> Option<String> {
  let all = pieces(title);
  let at = (1..all.len()).rev().find(|&i| match video(all[i].text) {
    Video::Sure => true,
    Video::Maybe => doubtful && all[i].sep == Sep::Bar,
    Video::No => false,
  })?;
  let (head, tail) = (span(title, &all[..at]), &all[at + 1..]);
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
    let joins = end
      .first()
      .is_some_and(|w| matches!(w.as_str(), "in" | "on" | "the" | "and"));
    !joins && (end.len() > 1 || any(end, &["lyrics"]) || any(end, PICTURE))
  };
  let mut ends = starts
    .iter()
    .copied()
    .skip(1)
    .filter(|&i| video(&title[i..]) != Video::No);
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
  "soundtrack", "ost", "hits", "discography",
];
#[rustfmt::skip]
const NO_SONG_PHRASES: &[&str] = &[
  "dj set", "live set", "full set", "boiler room", "full album", "full ep", "radio show", "live at", "live in",
  "live from", "live on", "live session", "best of", "greatest hits", "top 10", "top 50", "top 100", "1 hour",
  "one hour", "sped up", "bass boosted",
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
