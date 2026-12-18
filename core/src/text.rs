//! What "the same title" and "the same artist" mean: folding, the parts of a title, artist names. The lookups
//! (`enrich`) and the titles of downloads (`titles`) both read with it. Nothing in here reaches the network or the disk.

// Some of it only a lookup needs.
#![cfg_attr(not(feature = "online"), allow(dead_code))]

use std::collections::BTreeSet;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Longest title, artist, album or comment that is read, in characters. A longer one is no name.
pub(crate) const MAX_TEXT: usize = 500;

pub(crate) fn too_long(s: &str) -> bool {
  s.len() > MAX_TEXT && s.chars().nth(MAX_TEXT).is_some()
}

/// Comparison text: compatibility-decomposed, lower-cased, Latin, Greek and Cyrillic accents removed,
/// punctuation turned into single spaces. Marks that change a letter in other scripts (Japanese
/// voicing marks, Indic vowel signs) are kept.
pub(crate) fn fold(s: &str) -> String {
  let lower: Vec<char> = s.nfkd().collect::<String>().to_lowercase().nfkd().collect();
  let mut out = String::with_capacity(s.len());
  let space = |out: &mut String| {
    if !out.is_empty() && !out.ends_with(' ') {
      out.push(' ');
    }
  };
  for (i, &c) in lower.iter().enumerate() {
    let letter = |j: Option<usize>| j.and_then(|j| lower.get(j)).is_some_and(|c| c.is_alphanumeric());
    let (before, after) = (letter(i.checked_sub(1)), letter(Some(i + 1)));
    match c {
      '\u{300}'..='\u{36f}' => {}
      '\'' | '\u{2018}' | '\u{2019}' | '\u{201b}' | '\u{2bc}' | '\u{2b9}' | '\u{2032}' | '`' | '\u{b4}' => {}
      '\u{f8}' => out.push('o'),
      '\u{142}' => out.push('l'),
      '\u{111}' | '\u{f0}' => out.push('d'),
      '\u{fe}' => out.push_str("th"),
      '\u{df}' => out.push_str("ss"),
      '\u{e6}' => out.push_str("ae"),
      '\u{153}' => out.push_str("oe"),
      '\u{131}' => out.push('i'),
      '\u{3c2}' => out.push('\u{3c3}'), // final sigma
      '&' | '+' => {
        space(&mut out);
        out.push_str("and ");
      }
      '$' if before || after => out.push('s'),
      '!' if before && after => out.push('i'),
      c if c.is_alphanumeric() || is_combining_mark(c) => out.push(c),
      _ => space(&mut out),
    }
  }
  out.trim().nfc().collect()
}

/// `fold` without spaces, so "AC/DC" meets "ACDC" and "JAY-Z" meets "Jay Z". Text made only of
/// signs ("!!!", "+") keeps its signs, so it never compares equal to an empty text.
pub(crate) fn key(s: &str) -> String {
  if !s.chars().any(char::is_alphanumeric) {
    return s
      .nfkc()
      .filter(|c| !c.is_whitespace())
      .collect::<String>()
      .to_lowercase();
  }
  fold(s).chars().filter(|c| *c != ' ').collect()
}

/// The key of an artist name: a leading "The" or a trailing ", The" does not count.
pub(crate) fn name_key(s: &str) -> String {
  let f = fold(s);
  let f = f.strip_prefix("the ").unwrap_or(&f);
  let f = f.strip_suffix(" the").unwrap_or(f);
  if s.chars().any(char::is_alphanumeric) {
    f.chars().filter(|c| *c != ' ').collect()
  } else {
    key(s)
  }
}

/// The key of a song title without its extras; "Pt." counts as "Part", "'n'" as "and".
pub(crate) fn title_key(base: &str) -> String {
  if !base.chars().any(char::is_alphanumeric) {
    return key(base);
  }
  fold(base)
    .split(' ')
    .map(|w| match w {
      "pt" => "part",
      "n" => "and",
      w => w,
    })
    .collect()
}

/// What makes a recording its own recording. Two songs are the same only with the same kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
  Live,
  Remix,
  DjMix,
  Acoustic,
  Demo,
  Instrumental,
  Speed,
  Cover,
  Rerecorded,
  Orchestral,
  Language,
}

/// A title taken apart.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Title {
  /// The title without extras, as written.
  pub base: String,
  /// Names after "feat.".
  pub feats: Vec<String>,
  pub kinds: BTreeSet<Kind>,
  /// The words that name the version ("todd", "terry"), without the generic ones.
  pub words: BTreeSet<String>,
  /// The extras that name the version, as written ("Live at Wembley"), for a lyrics lookup.
  pub version_text: Vec<String>,
  /// An extra says "remaster".
  pub remaster: bool,
}

impl Title {
  pub fn key(&self) -> String {
    title_key(&self.base)
  }

  /// The song as it is, not a live, remix, acoustic or other version of its own.
  pub fn is_plain(&self) -> bool {
    self.kinds.is_empty()
  }

  fn take(&mut self, text: &str, extra: Extra) {
    match extra {
      Extra::Unknown => {}
      Extra::Same => self.remaster |= says_remaster(text),
      Extra::Feat(names) => self.feats.extend(names),
      Extra::Version(kinds, words) => {
        self.kinds.extend(kinds);
        self.words.extend(words);
        self.version_text.push(text.trim().to_string());
      }
    }
  }
}

/// What a bracket, a suffix or a MusicBrainz comment says about a recording.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Extra {
  /// Not an extra the app knows: part of the title.
  Unknown,
  /// The same recording (a remaster, an edition, an edit, video noise).
  Same,
  Feat(Vec<String>),
  /// A recording of its own.
  Version(BTreeSet<Kind>, BTreeSet<String>),
}

/// Where an extra stood: what reads as one differs.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
  /// In brackets: "with X" names a guest.
  Bracket,
  /// After " - ": "Oasis - Live Forever" must stay a title, so a version needs its usual shape.
  Tail,
  /// A MusicBrainz comment ("live, 1986-07-12: Wembley").
  Comment,
}

pub(crate) const PAIRS: [(char, char); 6] = [
  ('(', ')'),
  ('[', ']'),
  ('{', '}'),
  ('\u{3010}', '\u{3011}'),
  ('\u{ff08}', '\u{ff09}'),
  ('\u{ff3b}', '\u{ff3d}'),
];

/// Whether `c` is a dash of any kind that may stand between an artist and a title.
pub(crate) fn is_dash(c: char) -> bool {
  matches!(c, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{fe58}' | '\u{ff0d}')
}

/// Every such dash as a plain "-".
fn plain_dashes(s: &str) -> String {
  s.chars().map(|c| if is_dash(c) { '-' } else { c }).collect()
}

/// Takes `raw` apart: brackets, dash and pipe suffixes and "feat." are read; what the app does not
/// know stays in the title.
pub(crate) fn parse_title(raw: &str) -> Title {
  let mut t = Title::default();
  let s: String = plain_dashes(&raw.nfc().take(MAX_TEXT).collect::<String>());
  let chars: Vec<char> = s.chars().collect();
  let closing = brackets(&chars);
  let mut kept = String::new();
  let mut i = 0;
  while i < chars.len() {
    let Some(end) = closing[i] else {
      kept.push(chars[i]);
      i += 1;
      continue;
    };
    let inside: String = chars[i + 1..end].iter().collect();
    match classify(&inside, Place::Bracket) {
      Extra::Unknown => kept.extend(&chars[i..=end]),
      extra => {
        t.take(&inside, extra);
        kept.push(' ');
      }
    }
    i = end + 1;
  }
  let mut base = squeeze(&kept);
  // Suffixes, last first: "Song - Live - 2011 Remaster", "Song | Official Video".
  loop {
    let cut = [" - ", " | ", " // ", " \u{b7} "]
      .iter()
      .filter_map(|sep| base.rfind(sep).map(|at| (at, sep.len())))
      .max();
    let Some((at, len)) = cut else { break };
    let tail = base[at + len..].to_string();
    match classify(&tail, Place::Tail) {
      Extra::Unknown => break,
      extra => {
        t.take(&tail, extra);
        base.truncate(at);
        base = base.trim_end().to_string();
      }
    }
  }
  if let Some((at, len)) = feat_at(&base) {
    // In "Artist feat. X - Title" the guest ends at the dash.
    let rest = &base[at + len..];
    let (guest, title) = rest.split_once(" - ").map_or((rest, None), |(g, t)| (g, Some(t)));
    let names = names_in(guest);
    let head = base[..at].trim_end();
    if !names.is_empty() && !head.is_empty() {
      t.feats.extend(names);
      base = title.map_or(head.to_string(), |title| format!("{head} - {title}"));
    }
  }
  base = strip_noise_tail(base.trim());
  t.base = if base.is_empty() { squeeze(&s) } else { base };
  t
}

/// For every opening bracket the index of the one that closes it, found in one pass.
pub(crate) fn brackets(chars: &[char]) -> Vec<Option<usize>> {
  let mut closing = vec![None; chars.len()];
  let mut open: [Vec<usize>; PAIRS.len()] = Default::default();
  for (i, c) in chars.iter().enumerate() {
    for (pair, open) in PAIRS.iter().zip(&mut open) {
      if *c == pair.0 {
        open.push(i);
      } else if *c == pair.1 {
        if let Some(start) = open.pop() {
          closing[start] = Some(i);
        }
      }
    }
  }
  closing
}

fn squeeze(s: &str) -> String {
  s.split_whitespace().collect::<Vec<_>>().join(" ")
}

const NOISE_TAILS: [&str; 8] = [
  "official music video",
  "official lyric video",
  "official lyrics video",
  "official video",
  "official audio",
  "lyrics video",
  "lyric video",
  "music video",
];

fn strip_noise_tail(s: &str) -> String {
  for tail in NOISE_TAILS {
    if s.len() > tail.len() && s.is_char_boundary(s.len() - tail.len()) {
      let (head, end) = s.split_at(s.len() - tail.len());
      if end.eq_ignore_ascii_case(tail) && head.ends_with(' ') && !head.trim().is_empty() {
        return head.trim().to_string();
      }
    }
  }
  s.to_string()
}

const FEAT_WORDS: [&str; 5] = ["featuring ", "feat. ", "feat ", "ft. ", "ft "];

/// Where an inline " feat. " starts and how long the marker is (with its spaces).
fn feat_at(s: &str) -> Option<(usize, usize)> {
  let b = s.as_bytes();
  for (i, _) in b.iter().enumerate().filter(|(_, c)| **c == b' ') {
    for w in FEAT_WORDS {
      let end = i + 1 + w.len();
      if b.get(i + 1..end).is_some_and(|x| x.eq_ignore_ascii_case(w.as_bytes())) {
        return Some((i, 1 + w.len()));
      }
    }
  }
  None
}

/// What may stand between two names. "Simon & Garfunkel" is one name all the same: whole texts are
/// compared as well.
#[rustfmt::skip]
const LOOSE: &[&str] = &[
  ", ", ";", "\u{3001}", " & ", " and ", " x ", " vs. ", " vs ", " with ", "/", " + ",
];

fn names_in(s: &str) -> Vec<String> {
  Artists::parse(s).split
}

fn any(words: &[&str], list: &[&str]) -> bool {
  words.iter().any(|w| list.contains(w))
}

fn all(words: &[&str], list: &[&str]) -> bool {
  !words.is_empty() && words.iter().all(|w| list.contains(w) || is_number(w))
}

fn is_number(w: &str) -> bool {
  !w.is_empty() && w.bytes().all(|c| c.is_ascii_digit())
}

/// "20th", "2011": a number with or without its ending.
fn ordinal(w: &str) -> bool {
  let digits = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
  is_number(digits) && matches!(&w[digits.len()..], "" | "st" | "nd" | "rd" | "th")
}

// The word lists below are spelled the way `fold` writes them: lower case, no accents.

#[rustfmt::skip]
const REMASTER: &[&str] = &[
  "remaster", "remastered", "remasters", "remastering", "remasterizado", "remasterizada", "remasterise",
  "remasterisee",
];
/// Words that name an edition; `EDITION_OK` is what may stand next to them.
#[rustfmt::skip]
const EDITION: &[&str] = &[
  "anniversary", "deluxe", "expanded", "special", "collectors", "collector", "limited", "legacy", "bonus", "platinum",
];
#[rustfmt::skip]
const EDITION_OK: &[&str] = &[
  "anniversary", "deluxe", "expanded", "special", "collectors", "collector", "limited", "legacy", "bonus", "platinum",
  "super", "edition", "version", "track", "tracks", "disc", "the", "in", "of", "digital", "digitally", "remaster",
  "remastered", "remasters", "year", "years", "hd", "hq", "audio", "album", "stereo", "mono", "reissue", "release",
  "original", "official",
];
/// Texts made only of these are an edit or a name for the usual version; one of `EDIT_NAMES` must be there.
#[rustfmt::skip]
const EDIT: &[&str] = &[
  "radio", "single", "short", "long", "extended", "full", "length", "edit", "version", "video", "album", "lp", "ep",
  "inch", "us", "uk", "original", "the", "studio", "mono", "stereo", "recording", "explicit", "clean", "censored",
];
#[rustfmt::skip]
const EDIT_NAMES: &[&str] = &[
  "edit", "version", "extended", "length", "mono", "stereo", "radio", "explicit", "recording", "single",
];
/// Texts made only of these are video noise; one of `NOISE_STRONG` must be there.
#[rustfmt::skip]
const NOISE: &[&str] = &[
  "official", "video", "music", "audio", "lyric", "lyrics", "hd", "hq", "4k", "uhd", "1080p", "720p", "mv", "m", "v",
  "visualizer", "visualiser", "explicit", "clean", "clip", "videoclip", "oficial", "officiel", "officielle",
  "offizielles", "offizieller", "musikvideo", "letra", "letras", "paroles", "testo", "with", "con", "avec", "high",
  "quality", "color", "coded", "upgrade", "upscaled", "remastered", "remaster", "original", "sub", "subtitulado",
  "subtitulada", "vevo", "topic", "film", "on", "screen", "only",
];
#[rustfmt::skip]
const NOISE_STRONG: &[&str] = &[
  "official", "video", "audio", "lyric", "lyrics", "hd", "hq", "4k", "uhd", "1080p", "720p", "mv", "visualizer",
  "visualiser", "clip", "videoclip", "oficial", "officiel", "offizielles", "musikvideo", "letra", "paroles", "clean",
];
#[rustfmt::skip]
const REMIX: &[&str] = &[
  "remix", "remixes", "remixed", "rmx", "mix", "dub", "rework", "reworked", "bootleg", "mashup", "medley", "vip",
  "flip", "refix",
];
#[rustfmt::skip]
const DEMO: &[&str] = &[
  "demo", "demos", "draft", "rehearsal", "outtake", "rough", "sketch", "alternate", "alternative", "alt",
];
#[rustfmt::skip]
const LANGUAGES: &[&str] = &[
  "spanish", "english", "german", "french", "italian", "japanese", "korean", "chinese", "mandarin", "cantonese",
  "portuguese", "russian", "hindi", "arabic", "turkish", "polish", "dutch", "swedish", "espanol", "ingles", "italiano",
  "deutsch",
];
/// Words that only say "this is a version", never which one.
#[rustfmt::skip]
const GENERIC: &[&str] = &[
  "live", "remix", "rmx", "mix", "mixed", "remixed", "version", "the", "a", "an", "at", "in", "from", "on", "of", "by",
  "with", "and", "official", "recorded", "recording", "session", "sessions", "performance", "track", "audio", "video",
  "acoustic", "demo", "instrumental", "remaster", "remastered", "original", "hd", "hq", "lyrics", "lyric",
];
/// A "mix" that is the usual recording.
const NEUTRAL_MIX: &[&str] = &["original mix", "album mix", "mono mix", "stereo mix"];
/// How a version after " - " starts or ends.
#[rustfmt::skip]
const TAIL_ENDS: &[&str] = &[
  "version", "mix", "remix", "rmx", "edit", "live", "demo", "acoustic", "acustico", "acustica", "acoustique",
  "instrumental", "karaoke", "cover", "dub", "rework", "bootleg", "session", "sessions", "unplugged", "mashup", "flip",
  "vip", "reverb", "slowed", "nightcore", "vivo", "directo", "playback", "rehearsal", "outtake", "remaster",
  "remastered", "acapella", "cappella", "performance",
];
#[rustfmt::skip]
const LIVE_NEXT: &[&str] = &[
  "at", "in", "from", "on", "version", "session", "sessions", "acoustic", "performance", "recording", "video", "audio",
  "with", "edit", "mix", "remix",
];

/// Reads one extra.
pub(crate) fn classify(text: &str, place: Place) -> Extra {
  let folded = fold(text);
  let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
  let Some(first) = words.first().copied() else {
    return Extra::Same; // "( )" says nothing
  };
  // "feat. X", "feat.X", "featuring: X": what follows the marker. Without a name it is no guest.
  let after_first = || {
    let rest = text.trim().trim_start_matches(char::is_alphabetic);
    let names = names_in(rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':')));
    if names.is_empty() {
      Extra::Unknown
    } else {
      Extra::Feat(names)
    }
  };
  if words.len() > 1 && matches!(first, "feat" | "ft" | "featuring") {
    return after_first();
  }

  let kinds = version_kinds(&folded, &words);
  if !kinds.is_empty() && (place != Place::Tail || tail_shape(&words)) {
    // The year of a remaster is not the year of the recording.
    let remaster = |i: Option<usize>| i.and_then(|i| words.get(i)).is_some_and(|w| REMASTER.contains(w));
    let of_remaster = |i: usize| is_number(words[i]) && (remaster(i.checked_sub(1)) || remaster(Some(i + 1)));
    let named = (0..words.len()).filter(|i| !GENERIC.contains(&words[*i]) && !of_remaster(*i));
    return Extra::Version(kinds, named.map(|i| words[i].to_string()).collect());
  }
  if !kinds.is_empty() {
    return Extra::Unknown;
  }

  if any(&words, REMASTER)
    || NEUTRAL_MIX.contains(&folded.as_str())
    || (any(&words, EDITION) && words.iter().all(|w| EDITION_OK.contains(w) || ordinal(w)))
    || (first == "from" && words.len() > 1 && place != Place::Tail)
    || (all(&words, EDIT) && any(&words, EDIT_NAMES))
    || (all(&words, NOISE) && any(&words, NOISE_STRONG))
  {
    return Extra::Same;
  }
  if place == Place::Comment && (folded.contains("album version") || folded.contains("original version")) {
    return Extra::Same;
  }
  if place == Place::Bracket && first == "with" && words.len() > 1 {
    return after_first();
  }
  Extra::Unknown
}

/// Whether a title, a bracket or a comment says "remaster".
pub(crate) fn says_remaster(text: &str) -> bool {
  fold(text).split(' ').any(|w| REMASTER.contains(&w))
}

fn tail_shape(words: &[&str]) -> bool {
  let last = words.last().copied().unwrap_or_default();
  let live = words.first() == Some(&"live");
  TAIL_ENDS.contains(&last)
    || words.ends_with(&["sped", "up"])
    || (live && words.get(1).is_some_and(|w| LIVE_NEXT.contains(w) || is_number(w)))
    || (words.contains(&"live") && is_number(last))
    || (words.first() == Some(&"take") && words.len() == 2)
}

/// The kinds of version a folded text names; empty when it names none.
fn version_kinds(folded: &str, words: &[&str]) -> BTreeSet<Kind> {
  let padded = format!(" {folded} ");
  let has = |phrases: &[&str]| phrases.iter().any(|p| padded.contains(&format!(" {p} ")));
  // A neutral "mix" ("Original Mix", "Mono Mix") must not read as a remix.
  let mut rest = padded.clone();
  for p in NEUTRAL_MIX {
    rest = rest.replace(&format!(" {p} "), " ");
  }
  let mix_words: Vec<&str> = rest.split(' ').collect();

  let live = any(words, &["live", "unplugged", "concert"])
    || has(&["en vivo", "ao vivo", "en directo", "dal vivo", "en public"])
    || folded.contains("\u{30e9}\u{30a4}\u{30d6}");
  let edit_of_someone = any(words, &["edit"]) && !all(words, EDIT);
  let second_number = words.get(1).is_some_and(|w| is_number(w));
  let year_version = words.len() >= 2
    && words.len() <= 3
    && words.last() == Some(&"version")
    && is_number(words[words.len() - 2])
    && words[words.len() - 2].len() == 4;
  let tests = [
    (
      Kind::DjMix,
      has(&["dj mix", "dj mixed", "continuous mix", "megamix", "mixed by"]),
    ),
    (Kind::Live, live),
    (Kind::Remix, any(&mix_words, REMIX) || edit_of_someone),
    (
      Kind::Acoustic,
      any(words, &["acoustic", "acustico", "acustica", "acoustique", "stripped"]) || has(&["piano version"]),
    ),
    (
      Kind::Demo,
      any(words, DEMO)
        || (!live && any(words, &["session", "sessions"]))
        || has(&["early version"])
        || (words.len() <= 3 && words.first() == Some(&"take") && second_number),
    ),
    (
      Kind::Instrumental,
      any(
        words,
        &["instrumental", "instrumentals", "karaoke", "acapella", "playback"],
      ) || has(&["a cappella", "a capella", "backing track", "no vocals", "minus one"])
        || folded.contains("\u{30ab}\u{30e9}\u{30aa}\u{30b1}"),
    ),
    (
      Kind::Speed,
      any(
        words,
        &["slowed", "nightcore", "daycore", "reverb", "8d", "chipmunk", "432hz"],
      ) || has(&["sped up", "speed up", "bass boosted"]),
    ),
    (
      Kind::Cover,
      any(words, &["cover", "covers", "tribute"]) || has(&["in the style of", "made famous", "as made"]),
    ),
    (
      Kind::Rerecorded,
      any(words, &["rerecorded", "rerecording", "reimagined", "revisited"])
        || has(&["re recorded", "re recording", "taylors version", "new version"])
        || year_version,
    ),
    (
      Kind::Orchestral,
      any(
        words,
        &["orchestral", "symphonic", "orchestra", "philharmonic", "lullaby"],
      ) || has(&["music box", "8 bit", "string quartet"]),
    ),
    (Kind::Language, words.len() <= 3 && any(words, LANGUAGES)),
  ];
  tests.into_iter().filter(|t| t.1).map(|t| t.0).collect()
}

/// The artist names of a tag or a credit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Artists {
  /// The whole text, cleaned of channel endings, as written.
  pub whole: String,
  /// The same without the "feat." part.
  pub main_text: String,
  /// Main names, split at commas, semicolons and "feat." only (the house rule for tags).
  pub main: Vec<String>,
  /// Main names, also split at "&", "and", "x", "vs", "with", "/".
  pub split: Vec<String>,
  /// Names after "feat.".
  pub feats: Vec<String>,
}

/// Names that stand for nobody in particular, as keys.
#[rustfmt::skip]
const NOBODY: &[&str] = &[
  "unknownartist", "unknownartists", "unknown", "variousartists", "various", "variousartist", "va", "vvaa",
  "traditional", "trad", "tradicional", "traditionnel", "traditionell", "tradizionale", "volksweise", "folksong",
  "anonymous", "anon", "anonym", "anonyme", "anonimo", "noartist", "noartists", "none", "na", "unbekannt",
  "unbekannterkunstler", "artistadesconocido", "desconocido", "artisteinconnu", "inconnu", "sconosciuto",
  "variosartistas", "varios", "artistesdivers", "verschiedene", "verschiedeneinterpreten", "verschiedenekunstler",
  "artistivari", "autorivari", "publicdomain", "dialogue", "data",
];

/// "Traditional", "[unknown]", "Various Artists": names under which many artists are listed. A name
/// wholly in square brackets is MusicBrainz' way of saying so.
pub(crate) fn is_stand_in(name: &str) -> bool {
  let name = name.trim();
  (name.starts_with('[') && name.ends_with(']')) || NOBODY.contains(&key(name).as_str())
}

impl Artists {
  /// Empty for "Unknown Artist", "Traditional" and the like, also when only one of the names is that.
  pub fn parse(raw: &str) -> Artists {
    if too_long(raw) {
      return Artists::default();
    }
    let s = squeeze(&plain_dashes(&raw.nfc().collect::<String>()));
    let cleaned = clean_channel(&s);
    if is_stand_in(&cleaned) {
      return Artists::default();
    }
    let (main, feat) = split_feat(&cleaned);
    let comma = |t: &str| pieces(t, &[", ", ";", "\u{3001}"]);
    let loose = |t: &str| pieces(t, LOOSE);
    let all = Artists {
      main: comma(&main),
      split: loose(&main),
      feats: loose(&feat),
      main_text: main,
      whole: cleaned,
    };
    if all.main.iter().any(|n| is_stand_in(n)) {
      return Artists::default();
    }
    all
  }

  pub fn is_empty(&self) -> bool {
    self.main.is_empty()
  }

  /// The first main name, as written.
  pub fn lead(&self) -> &str {
    self.main.first().map(String::as_str).unwrap_or_default()
  }
}

/// "QueenVEVO", "Queen - Topic", "Queen Official" are the channel of Queen.
pub(crate) fn clean_channel(s: &str) -> String {
  let mut s = s.trim().to_string();
  for end in [
    " - Topic",
    "VEVO",
    " Official Channel",
    " (Official)",
    " [Official]",
    " Official",
  ] {
    if s.len() > end.len() && s.is_char_boundary(s.len() - end.len()) {
      let (head, tail) = s.split_at(s.len() - end.len());
      if tail.eq_ignore_ascii_case(end) && !head.trim().is_empty() {
        s = head.trim().to_string();
      }
    }
  }
  s
}

fn split_feat(s: &str) -> (String, String) {
  let opened = s.replace("(feat", " feat").replace("[feat", " feat");
  let opened = opened.replace("(ft", " ft").replace("[ft", " ft");
  match feat_at(&opened) {
    Some((at, len)) => {
      let rest = opened[at + len..].trim().trim_end_matches([')', ']']);
      (opened[..at].trim().to_string(), rest.to_string())
    }
    None => (s.to_string(), String::new()),
  }
}

/// What stands after "feat." in an artist's name, as written and whole; empty when nothing does.
pub(crate) fn feat_text(raw: &str) -> String {
  let s = squeeze(&raw.nfc().collect::<String>());
  // An opening bracket before the marker becomes a space, so the places stay the same.
  let opened = s.replace("(feat", " feat").replace("[feat", " feat");
  let opened = opened.replace("(ft", " ft").replace("[ft", " ft");
  let Some((at, len)) = feat_at(&opened) else {
    return String::new();
  };
  let mut rest = opened[at + len..].trim();
  // Only the bracket that was opened before the marker closes it: "feat. Mira (of Pine)" is whole.
  for (open, close) in [('(', ')'), ('[', ']')] {
    let count = |c: char| rest.matches(c).count();
    if rest.ends_with(close) && count(close) > count(open) {
      rest = rest[..rest.len() - 1].trim_end();
    }
  }
  rest.to_string()
}

/// Splits at separators, ASCII case ignored; empty pieces are dropped.
fn pieces(s: &str, seps: &[&str]) -> Vec<String> {
  let b = s.as_bytes();
  let (mut out, mut from, mut i) = (Vec::new(), 0, 0);
  while i < b.len() {
    let hit = seps.iter().find(|sep| {
      b.get(i..i + sep.len())
        .is_some_and(|x| x.eq_ignore_ascii_case(sep.as_bytes()))
    });
    match hit {
      // A separator starts and ends on character boundaries, so these slices always hold.
      Some(sep) => {
        out.push(&s[from..i]);
        i += sep.len();
        from = i;
      }
      None => i += 1,
    }
  }
  out.push(&s[from..]);
  let named = out.into_iter().map(str::trim).filter(|p| !p.is_empty());
  named.map(String::from).collect()
}

/// How sure two artist texts name the same artists. A named guest is part of which version it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Agree {
  #[default]
  No,
  /// The first artist is the same, but the answer does not name everyone our side does.
  Missing,
  /// Everyone our side names is there, and the answer names more.
  Extra,
  /// Every name on both sides is accounted for.
  All,
}

/// Somebody only the answer names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Guest {
  pub name: String,
  /// Keys of every name the guest goes by.
  keys: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Agreed {
  pub level: Agree,
  /// Whom the answer names on top.
  pub guests: Vec<Guest>,
  /// The answer names the artist of a tag that is not read as the artist (`Reading::tag`).
  pub tagged: bool,
}

impl Agreed {
  /// Whether the answer may be this song: everyone our side names is there.
  pub fn fits(&self) -> bool {
    self.level >= Agree::Extra
  }

  fn better(self, other: Agreed) -> Agreed {
    let rank = |a: &Agreed| (a.level, usize::MAX - a.guests.len());
    if rank(&other) > rank(&self) {
      other
    } else {
      self
    }
  }
}

/// Whether two answers name the same people on top of ours.
pub(crate) fn same_guests(a: &[Guest], b: &[Guest]) -> bool {
  let in_b = |g: &Guest| b.iter().any(|h| !g.keys.is_disjoint(&h.keys));
  a.len() == b.len() && a.iter().all(in_b)
}

/// One credited artist with every name it goes by.
#[derive(Clone, Debug, Default)]
pub(crate) struct Credit {
  pub names: Vec<String>,
  pub featured: bool,
  pub id: String,
  /// The artist is listed as a composer.
  pub composer: bool,
}

impl Credit {
  fn named(name: &str, featured: bool) -> Credit {
    Credit {
      names: vec![name.to_string()],
      featured,
      ..Credit::default()
    }
  }
}

/// A credit with its keys worked out.
struct Person<'a> {
  credit: &'a Credit,
  /// Named only by the answer's title or comment.
  by_title: bool,
  keys: BTreeSet<String>,
  /// Names that can be read as several: "Tyler, The Creator".
  pieces: Vec<BTreeSet<String>>,
}

impl Person<'_> {
  fn new(credit: &Credit, by_title: bool) -> Person<'_> {
    let split = |n: &String| -> BTreeSet<String> { pieces(n, LOOSE).iter().map(|p| name_key(p)).collect() };
    Person {
      credit,
      by_title,
      keys: credit.names.iter().map(|n| name_key(n)).collect(),
      pieces: credit.names.iter().map(split).filter(|p| p.len() > 1).collect(),
    }
  }

  /// Whether a guest's key names this person, or a part of the name.
  fn answers_to(&self, key: &str) -> bool {
    self.keys.contains(key) || self.pieces.iter().any(|p| p.contains(key))
  }

  /// Whether one of these keys, or several together, name this person.
  fn is_known(&self, keys: &BTreeSet<String>) -> bool {
    !self.keys.is_disjoint(keys) || self.pieces.iter().any(|p| p.is_subset(keys))
  }
}

/// Whether the first artist of the tag is in a credit list at all, as a guest or a second name too. `also`: names the
/// credited title features.
pub(crate) fn is_credited(ours: &Artists, credits: &[Credit], also: &[String]) -> bool {
  let lead = name_key(ours.lead());
  let named = credits.iter().any(|c| Person::new(c, false).answers_to(&lead));
  !lead.is_empty() && (named || also.iter().any(|n| name_key(n) == lead))
}

/// Compares a tag (with the guests our title names) to a credit list. `phrase`: the credit as one
/// text, `also`: names the credited title features.
pub(crate) fn agree(ours: &Artists, our_feats: &[String], credits: &[Credit], phrase: &str, also: &[String]) -> Agreed {
  if ours.is_empty() || credits.is_empty() {
    return Agreed::default();
  }
  let mut people: Vec<Person> = credits.iter().map(|c| Person::new(c, false)).collect();
  let also: Vec<Credit> = also.iter().map(|n| Credit::named(n, true)).collect();
  for c in &also {
    let k = name_key(&c.names[0]);
    if !people.iter().any(|p| p.answers_to(&k)) {
      people.push(Person::new(c, true));
    }
  }
  let guests: BTreeSet<String> = ours.feats.iter().chain(our_feats).map(|n| name_key(n)).collect();
  let guests_named = guests.iter().all(|g| people.iter().any(|p| p.answers_to(g)));
  let judge = |known: &dyn Fn(&Person) -> bool, covered: bool, first: bool| {
    let more = people.iter().filter(|p| !known(p)).map(|p| Guest {
      name: p.credit.names.first().cloned().unwrap_or_default(),
      keys: p.keys.clone(),
    });
    let more: Vec<Guest> = more.collect();
    let named = covered && guests_named;
    let level = match (named, first) {
      (true, _) if more.is_empty() => Agree::All,
      (_, false) => Agree::No,
      (true, true) => Agree::Extra,
      (false, true) => Agree::Missing,
    };
    Agreed {
      level,
      guests: if level == Agree::No { Vec::new() } else { more },
      tagged: false,
    }
  };

  let mut best = Agreed::default();
  let whole = name_key(phrase);
  if [&ours.whole, &ours.main_text].iter().any(|t| name_key(t) == whole) {
    // The credit as a whole is the tag; only names in the answer's title can be more.
    best = judge(&|p| !p.by_title || p.is_known(&guests), true, true);
  }
  let text = vec![ours.main_text.clone()];
  for names in [&text, &ours.main, &ours.split] {
    let keys: Vec<String> = names.iter().map(|n| name_key(n)).collect();
    let Some(lead) = keys.first() else { continue };
    // The first name must be a main artist: a guest is not the artist of the song.
    let mut mains = people.iter().filter(|p| !p.credit.featured);
    let first = mains.next().is_some_and(|p| p.keys.contains(lead));
    if !first && !mains.any(|p| p.keys.contains(lead)) {
      continue;
    }
    let covered = keys.iter().all(|k| people.iter().any(|p| p.keys.contains(k)));
    let all: BTreeSet<String> = keys.iter().chain(&guests).cloned().collect();
    best = best.better(judge(&|p| p.is_known(&all), covered, first));
  }
  best
}

/// The same for a credit that is only text ("A, B feat. C"): each way of splitting it is tried, the
/// best agreement counts.
pub(crate) fn agree_text(ours: &Artists, our_feats: &[String], theirs: &str, also: &[String]) -> Agreed {
  let t = Artists::parse(theirs);
  if t.is_empty() {
    return Agreed::default();
  }
  let text = vec![t.main_text.clone()];
  let mut best = Agreed::default();
  for names in [&text, &t.main, &t.split] {
    let mains = names.iter().map(|n| Credit::named(n, false));
    let credits: Vec<Credit> = mains.chain(t.feats.iter().map(|n| Credit::named(n, true))).collect();
    best = best.better(agree(ours, our_feats, &credits, &t.whole, also));
  }
  best
}

#[rustfmt::skip]
const GENERIC_TITLES: &[&str] = &[
  "intro", "outro", "interlude", "untitled", "skit", "prelude", "reprise", "overture", "introduction", "finale",
  "epilogue", "prologue", "instrumental", "theme", "encore", "bonus", "hidden", "silence", "medley", "jam", "unknown",
  "track", "part", "pt", "no", "i", "ii", "iii", "iv", "the",
];

/// Titles many songs of one artist share ("Intro", "Interlude II", "Track 01"): only the album can
/// tell them apart.
pub(crate) fn is_generic_title(base: &str) -> bool {
  let folded = fold(base);
  let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
  any(&words, GENERIC_TITLES) && all(&words, GENERIC_TITLES)
}

/// What tells one album from another: its title without edition and "live", and the words that name
/// a version ("Taylor's", "Wembley"). Empty for no album, and for a text too long to be one.
pub(crate) fn album_key(title: &str) -> String {
  if too_long(title) {
    return String::new();
  }
  let t = parse_title(title);
  let base = t.key();
  if base.is_empty() || t.words.is_empty() {
    return base;
  }
  let words: Vec<&str> = t.words.iter().map(String::as_str).collect();
  format!("{base} {}", words.join(" "))
}

/// The kinds an album title gives every song on it ("Live at X", "The Remixes").
pub(crate) fn album_kinds(album: &str) -> BTreeSet<Kind> {
  if too_long(album) {
    return BTreeSet::new();
  }
  let mut kinds = parse_title(album).kinds;
  if let Extra::Version(k, _) = classify(album, Place::Tail) {
    kinds.extend(k);
  }
  let folded = fold(album);
  if folded.split(' ').any(|w| matches!(w, "unplugged" | "concert")) {
    kinds.insert(Kind::Live);
  }
  // "Covers", "The Sessions", a language: such an album's name says nothing about each song.
  kinds.retain(|k| !matches!(k, Kind::DjMix | Kind::Language | Kind::Cover | Kind::Demo));
  kinds
}

/// One way to read a song's title and artist.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
  pub title: Title,
  pub artist: Artists,
  /// False: the artist was taken out of the title ("Artist - Title"), not out of the artist tag.
  pub sure: bool,
  /// Guests known only from the file name or the album. They must be in an answer like the title's
  /// own, but they are never sent.
  pub hinted: Vec<String>,
  /// The artist tag when it is not read as the artist: an uploader, or a guest.
  pub tag: Vec<String>,
}

impl Reading {
  /// Compares with a credit list; see [`agree`].
  pub fn agree(&self, credits: &[Credit], phrase: &str, also: &[String]) -> Agreed {
    self.with_tag(&|feats| agree(&self.artist, feats, credits, phrase, also))
  }

  /// Compares with a credit that is only text.
  pub fn agree_text(&self, theirs: &str, also: &[String]) -> Agreed {
    self.with_tag(&|feats| agree_text(&self.artist, feats, theirs, also))
  }

  fn with_tag(&self, ask: &dyn Fn(&[String]) -> Agreed) -> Agreed {
    let mut feats: Vec<String> = self.title.feats.iter().chain(&self.hinted).cloned().collect();
    let agreed = ask(&feats);
    if self.tag.is_empty() {
      return agreed;
    }
    feats.extend(self.tag.iter().cloned());
    match ask(&feats) {
      with if with.fits() => Agreed { tagged: true, ..with },
      _ => agreed,
    }
  }

  /// A live song that says where or when: words like "Wembley" or "1986", not "tour" or the artist.
  pub fn names_concert(&self) -> bool {
    let own = fold(&format!("{} {}", self.artist.whole, self.title.base));
    let own: Vec<&str> = own.split(' ').collect();
    let says = |w: &String| {
      if is_number(w) {
        return w.len() == 4 && (w.starts_with("19") || w.starts_with("20"));
      }
      !LIVE_ANYWHERE.contains(&w.as_str()) && !own.contains(&w.as_str()) && (!w.is_ascii() || w.len() > 2)
    };
    self.title.kinds.contains(&Kind::Live) && self.title.words.iter().any(says)
  }
}

/// Words that fit any concert, so they prove nothing.
#[rustfmt::skip]
const LIVE_ANYWHERE: &[&str] = &[
  "concert", "concerts", "concierto", "konzert", "tour", "show", "gig", "stage", "onstage", "tv", "television", "radio",
  "broadcast", "bbc", "studio", "band", "solo", "duet", "piano", "guitar", "orchestra", "unplugged", "festival", "arena",
  "stadium", "theatre", "theater", "hall", "venue", "vivo", "directo", "dal", "public", "publico", "publique", "full",
  "long", "short", "extended", "edit", "cut", "take", "part", "set", "encore", "intro", "outro", "medley", "bonus",
  "deluxe", "edition", "single", "album", "new", "old", "early", "late", "first", "second", "last", "final", "best",
  "night", "day", "morning", "evening", "world", "summer", "winter", "spring", "autumn", "fall", "january", "february",
  "march", "april", "may", "june", "july", "august", "september", "october", "november", "december", "monday",
  "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "music", "song", "songs", "recordings",
  "performed", "performing", "for", "out", "off", "this", "that", "his", "her", "our", "your", "all", "one", "two",
  "reverb", "slowed", "sped", "remixed", "stripped", "cover", "feat", "featuring", "clip", "streaming", "stream",
  "lockdown", "quarantine", "youtube", "spotify", "apple", "amazon", "vevo", "exclusive",
];

/// The ways to read `title` and `artist`, best first, at most two. Empty: no title or no artist.
pub(crate) fn readings(title: &str, artist: &str) -> Vec<Reading> {
  let ours = Artists::parse(artist);
  // The artist's own name goes first: in "Black Magic - Little Mix" the end is no remix.
  let dashed = plain_dashes(title);
  let own = |side: &str| !ours.is_empty() && [&ours.whole, ours.lead()].iter().any(|a| name_key(a) == name_key(side));
  let title = match (dashed.split_once(" - "), dashed.rsplit_once(" - ")) {
    (Some((l, r)), _) if own(l) && !r.trim().is_empty() => r,
    (_, Some((l, r))) if own(r) && !l.trim().is_empty() => l,
    _ => dashed.as_str(),
  };
  let whole = parse_title(title);
  if whole.base.is_empty() {
    return Vec::new();
  }
  let reading = |base: &str, artist: Artists, feats: &[String], sure: bool| {
    let mut title = Title {
      base: base.trim().to_string(),
      ..whole.clone()
    };
    title.feats.extend(feats.iter().cloned());
    Reading {
      title,
      artist,
      sure,
      hinted: Vec::new(),
      tag: if sure { Vec::new() } else { ours.split.clone() },
    }
  };
  let sides = whole.base.split_once(" - ").map(|(l, r)| (l.trim(), r.trim()));
  let Some((l, r)) = sides.filter(|(l, r)| !l.is_empty() && !r.is_empty()) else {
    if ours.is_empty() {
      return Vec::new();
    }
    return vec![reading(&whole.base, ours.clone(), &[], true)];
  };
  // The artist on one side of the dash: ours, perhaps with guests the tag leaves out.
  let as_ours = |side: &str| {
    let agreed = agree_text(&ours, &[], side, &[]);
    let more = agreed.guests.iter().map(|g| g.name.clone());
    let feats: Vec<String> = more.chain(Artists::parse(side).feats).collect();
    (agreed.level != Agree::No).then_some(feats)
  };
  if let Some(feats) = as_ours(l) {
    return vec![reading(r, ours.clone(), &feats, true)];
  }
  if let Some(feats) = as_ours(r) {
    return vec![reading(l, ours.clone(), &feats, true)];
  }
  let left = Artists::parse(l);
  let mut out = Vec::new();
  if !ours.is_empty() {
    out.push(reading(&whole.base, ours.clone(), &[], true));
  }
  if !left.is_empty() {
    out.push(reading(r, left.clone(), &left.feats, false));
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn folding() {
    assert_eq!(fold("Beyonce\u{301} & JAY-Z"), "beyonce and jay z");
    assert_eq!(key("AC/DC"), key("ACDC"));
    assert_eq!(key("Ke$ha"), "kesha");
    assert_eq!(key("P!nk"), "pink");
    assert_eq!(name_key("The Beatles"), name_key("Beatles, The"));
    assert_eq!(name_key("Florence + The Machine"), name_key("Florence and the Machine"));
    assert_eq!(key("Sigur R\u{f3}s"), "sigurros");
    assert_eq!(key("M\u{d8}"), "mo");
    // Signs only: kept, never equal to nothing or to each other.
    assert_eq!(key("!!!"), "!!!");
    assert_ne!(key("+"), key("\u{f7}"));
    assert_ne!(title_key("???"), "");
    assert_eq!(key("\u{5742}\u{672c} \u{4e5d}"), key("\u{5742}\u{672c}\u{4e5d}"));
    // Japanese voicing marks and Cyrillic stay readable: ga is not ka.
    assert_ne!(key("\u{304c}"), key("\u{304b}"));
    assert_eq!(
      key("\u{413}\u{440}\u{443}\u{43f}\u{43f}\u{430}"),
      "\u{433}\u{440}\u{443}\u{43f}\u{43f}\u{430}"
    );
    // Full-width letters are the plain ones.
    assert_eq!(key("\u{ff21}\u{ff22}"), "ab");
  }

  #[test]
  fn titles_come_apart() {
    for (raw, base) in [
      ("Bohemian Rhapsody (Remastered 2011)", "Bohemian Rhapsody"),
      ("Bohemian Rhapsody - Remastered 2011", "Bohemian Rhapsody"),
      ("Bohemian Rhapsody - 2011 Remaster", "Bohemian Rhapsody"),
      ("Africa - Long Version", "Africa"),
      ("Africa (Single Version)", "Africa"),
      ("Song - 20th Anniversary Edition", "Song"),
      ("Song (20th Anniversary Deluxe Edition) [Official Audio]", "Song"),
      (
        "Queen - Bohemian Rhapsody (Official Video)",
        "Queen - Bohemian Rhapsody",
      ),
      ("Hello Official Music Video", "Hello"),
      ("Song | Official Video", "Song"),
      ("Song (Original Mix)", "Song"),
      ("Song (Radio Edit)", "Song"),
      ("Song (From \"A Film\")", "Song"),
      ("Song [4K HD]", "Song"),
      ("(Don't Fear) The Reaper", "(Don't Fear) The Reaper"),
      ("Song (Part 2)", "Song (Part 2)"),
      ("Live and Let Die", "Live and Let Die"),
      ("Oasis - Live Forever", "Oasis - Live Forever"),
      ("Jason Isbell - Cover Me Up", "Jason Isbell - Cover Me Up"),
      ("Anti-Hero", "Anti-Hero"),
      ("Song \u{2013} Remastered", "Song"),
      ("Official", "Official"),
      ("[", "["),
    ] {
      let t = parse_title(raw);
      assert_eq!(t.base, base, "{raw}");
      assert!(t.is_plain(), "{raw}: {:?}", t.kinds);
    }
    let t = parse_title("Crazy in Love (feat. JAY-Z) [Official Video]");
    assert_eq!(t.base, "Crazy in Love");
    assert_eq!(t.feats, ["JAY-Z"]);
    let t = parse_title("Crazy in Love ft. JAY-Z");
    assert_eq!((t.base.as_str(), t.feats.len()), ("Crazy in Love", 1));
  }

  #[test]
  fn versions_are_their_own() {
    for (raw, kind) in [
      ("Love of My Life - Live at Wembley / Remastered 2011", Kind::Live),
      ("Song (Ao Vivo)", Kind::Live),
      ("Song (Live, European Tour / 1979)", Kind::Live),
      ("Song - Live 1986", Kind::Live),
      ("Come Together - 2019 Mix", Kind::Remix),
      ("Song (Tiesto Edit)", Kind::Remix),
      ("Love Story (Taylor's Version)", Kind::Rerecorded),
      ("Song (1995 Version)", Kind::Rerecorded),
      ("Song (Slowed + Reverb)", Kind::Speed),
      ("Song (Karaoke Version)", Kind::Instrumental),
      ("Song (Spanish Version)", Kind::Language),
      ("Song - Acoustic", Kind::Acoustic),
      ("Song (Demo)", Kind::Demo),
    ] {
      let t = parse_title(raw);
      assert!(t.kinds.contains(&kind), "{raw}: {:?}", t.kinds);
      assert!(!t.base.contains('('), "{raw}: {}", t.base);
    }
    let t = parse_title("Hotel California (Live on MTV, 1994)");
    assert_eq!(t.base, "Hotel California");
    assert!(t.words.contains("mtv") && t.words.contains("1994"));
    let t = parse_title("Missing (Todd Terry Remix)");
    assert_eq!(t.words.iter().cloned().collect::<Vec<_>>(), ["terry", "todd"]);
  }

  #[test]
  fn comments_from_musicbrainz() {
    let c = |s: &str| classify(s, Place::Comment);
    let is = |s: &str, kind| matches!(c(s), Extra::Version(k, _) if k.contains(&kind));
    for same in ["album version", "US 7\u{2033} version", "2011 remaster"] {
      assert_eq!(c(same), Extra::Same, "{same}");
    }
    assert_eq!(c("no rap version"), Extra::Unknown);
    assert!(is(
      "live, 1980-07-29: Santa Monica Civic Auditorium, Santa Monica, CA, USA",
      Kind::Live
    ));
    assert!(is("part of a \u{201c}X\u{201d} DJ\u{2010}mix", Kind::DjMix));
    assert!(is("2001 5.1 mix", Kind::Remix));
    assert!(is("instrumental album version", Kind::Instrumental));
    assert!(!is("\u{201c}Amplified Heart\u{201d} album original mix", Kind::Remix));
  }

  #[test]
  fn artists_agree() {
    let credit = |names: &[&str], featured| Credit {
      names: names.iter().map(|s| s.to_string()).collect(),
      featured,
      ..Credit::default()
    };
    let check = |tag: &str, credits: &[Credit], phrase: &str, want: Agree| {
      let got = agree(&Artists::parse(tag), &[], credits, phrase, &[]);
      assert_eq!(got.level, want, "{tag} / {phrase}");
    };
    let duo = [credit(&["Simon & Garfunkel"], false)];
    check("Simon and Garfunkel", &duo, "Simon & Garfunkel", Agree::All);
    check("Simon", &duo, "Simon & Garfunkel", Agree::No);
    let two = [credit(&["Queen"], false), credit(&["David Bowie"], false)];
    check("Queen & David Bowie", &two, "Queen & David Bowie", Agree::All);
    check("David Bowie, Queen", &two, "Queen & David Bowie", Agree::All);
    check("Queen", &two, "Queen & David Bowie", Agree::Extra);
    check("Queen, Elton John", &two, "Queen & David Bowie", Agree::Missing);
    check("David Bowie", &two, "Queen & David Bowie", Agree::No);
    let feat = [
      credit(&["Beyonc\u{e9}"], false),
      credit(&["JAY\u{2010}Z", "Jay Z"], true),
    ];
    let phrase = "Beyonc\u{e9} feat. JAY\u{2010}Z";
    check("Beyonce", &feat, phrase, Agree::Extra);
    check("Beyonce feat. Nas", &feat, phrase, Agree::Missing);
    check("Beyonce, Jay-Z", &feat, phrase, Agree::All);
    check("Beyonce feat. Jay-Z", &feat, phrase, Agree::All);
    check("Jay-Z", &feat, phrase, Agree::No);
    check(
      "Johnny Cash",
      &[credit(&["Nine Inch Nails"], false)],
      "Nine Inch Nails",
      Agree::No,
    );
    // An alias in another script.
    let sakamoto = [credit(&["\u{5742}\u{672c}\u{4e5d}", "Kyu Sakamoto"], false)];
    check("Kyu Sakamoto", &sakamoto, "\u{5742}\u{672c}\u{4e5d}", Agree::All);
    // A name that looks like two, as a guest and as the artist.
    let tyler = [credit(&["Kali Uchis"], false), credit(&["Tyler, The Creator"], true)];
    let phrase = "Kali Uchis feat. Tyler, The Creator";
    check("Kali Uchis feat. Tyler, The Creator", &tyler, phrase, Agree::All);
    check("Kali Uchis", &tyler, phrase, Agree::Extra);
    check(
      "Tyler, the Creator",
      &[credit(&["Tyler, The Creator"], false)],
      "Tyler, The Creator",
      Agree::All,
    );
    let text = |tag: &str, feats: &[String], theirs: &str| agree_text(&Artists::parse(tag), feats, theirs, &[]).level;
    assert_eq!(
      text("Beyonc\u{e9}", &["JAY-Z".into()], "Beyonc\u{e9}, JAY-Z"),
      Agree::All
    );
    assert_eq!(text("AC/DC", &[], "ACDC"), Agree::All);
    assert_eq!(text("Queen", &[], "Queens of the Stone Age"), Agree::No);
    assert!(Artists::parse("Various Artists").is_empty() && Artists::parse("Unknown Artist").is_empty());
    assert_eq!(Artists::parse("QueenVEVO").lead(), "Queen");
    assert_eq!(Artists::parse("Queen - Topic").lead(), "Queen");
  }

  #[test]
  fn youtube_titles() {
    let got = |title: &str, artist: &str| -> Vec<(String, String, bool)> {
      let all = readings(title, artist);
      all
        .into_iter()
        .map(|r| (r.title.base, r.artist.lead().to_string(), r.sure))
        .collect()
    };
    let one = |t: &str, a: &str, sure| (t.to_string(), a.to_string(), sure);
    let queen = || one("Bohemian Rhapsody", "Queen", true);
    assert_eq!(
      got("Queen - Bohemian Rhapsody (Official Video)", "Queen Official"),
      [queen()]
    );
    assert_eq!(got("Bohemian Rhapsody - Queen", "Queen"), [queen()]);
    assert_eq!(
      got("Black Magic - Little Mix", "Little Mix"),
      [one("Black Magic", "Little Mix", true)]
    );
    assert_eq!(
      got("Lightning Crashes - Live", "Live"),
      [one("Lightning Crashes", "Live", true)]
    );
    assert!(readings("Lightning Crashes - Live", "Live")[0].title.is_plain());
    // An uploader in the artist tag: the tag is tried first, the title's own artist second.
    assert_eq!(
      got("Queen - Bohemian Rhapsody", "Some Uploader"),
      [
        one("Queen - Bohemian Rhapsody", "Some Uploader", true),
        one("Bohemian Rhapsody", "Queen", false)
      ]
    );
    assert_eq!(
      got("Queen - Bohemian Rhapsody", ""),
      [one("Bohemian Rhapsody", "Queen", false)]
    );
    assert_eq!(got("Bohemian Rhapsody", ""), []);
    assert_eq!(got("", "Queen"), []);
  }

  #[test]
  fn brackets_are_paired_in_one_pass() {
    let pairs = |s: &str| brackets(&s.chars().collect::<Vec<_>>());
    assert_eq!(pairs("a(b(c)d)")[1], Some(7));
    assert_eq!(pairs("a(b(c)d)")[3], Some(5));
    assert_eq!(pairs(")("), [None, None]);
    assert_eq!(pairs("([)]")[..2], [Some(2), Some(3)]);
    // Going through the rest of the text for every bracket would take hours.
    let many = vec!['('; 2_000_000];
    assert!(brackets(&many).iter().all(Option::is_none));
    // A text longer than any title is cut.
    assert_eq!(parse_title(&"(".repeat(100_000)).base.len(), MAX_TEXT);
    assert!(Artists::parse(&"a".repeat(MAX_TEXT + 1)).is_empty());
    assert!(!too_long(&"\u{e9}".repeat(MAX_TEXT)) && too_long(&"\u{e9}".repeat(MAX_TEXT + 1)));
  }

  #[test]
  fn guests_in_titles() {
    let feats = |s: &str| parse_title(s).feats;
    for s in [
      "Song (feat. A)",
      "Song (feat.A)",
      "Song [Featuring: A]",
      "Song (with A)",
      "Song ft. A",
    ] {
      assert_eq!(feats(s), ["A"], "{s}");
    }
    let t = parse_title("Dua Lipa ft. A - Song");
    assert_eq!((t.base.as_str(), t.feats), ("Dua Lipa - Song", vec!["A".to_string()]));
    // A marker without a name is no guest, and the title keeps it.
    assert_eq!(parse_title("Song (feat. ...)").base, "Song (feat. ...)");
  }

  #[test]
  fn album_names() {
    let same = |a: &str, b: &str| album_key(a) == album_key(b);
    assert!(same("Thriller (25th Anniversary Edition)", "Thriller"));
    assert!(same("Hell Freezes Over (Remastered) [Live]", "Hell Freezes Over"));
    assert!(!same("Queen (Live in Rome)", "Queen (Live in Oslo)"));
    assert!(!same("Red (Taylor's Version)", "Red"));
    assert_eq!(album_key(""), "");
    let kinds = |s: &str| album_kinds(s).into_iter().collect::<Vec<_>>();
    assert_eq!(kinds("Red (Taylor's Version)"), [Kind::Rerecorded]);
    assert_eq!(kinds("MTV Unplugged in New York"), [Kind::Live]);
    assert_eq!(kinds("The Concert in Central Park"), [Kind::Live]);
    assert_eq!(kinds("Covers"), []);
  }

  #[test]
  fn concerts_are_named_by_place_or_year() {
    let names = |title: &str| readings(title, "Queen")[0].names_concert();
    for t in ["Song (Live at Wembley)", "Song - Live 1986", "Song (Live in Rio)"] {
      assert!(names(t), "{t}");
    }
    for t in [
      "Song (Live)",
      "Song (Live / Remastered 2011)",
      "Song - Live - 2011 Remaster",
      "Song (Live at the BBC)",
      "Song (Live on Tour)",
      "Song (Queen Live)",
      "Song (Live, 12)",
      "Song at Wembley",
    ] {
      assert!(!names(t), "{t}");
    }
  }

  #[test]
  fn generic_titles() {
    for t in ["Intro", "Interlude II", "Untitled", "Track 01", "Skit 3"] {
      assert!(is_generic_title(t), "{t}");
    }
    for t in ["Intro to Love", "Hello", "1979", "22", "The Introduction of Me"] {
      assert!(!is_generic_title(t), "{t}");
    }
  }
}
