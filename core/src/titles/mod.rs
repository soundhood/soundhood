//! What a song's title and artist should be when its tags came from a video: "Song - Band" by "Band" is "Song".
//! Contract: core/CONTRACT.md. Nothing here reaches the network, the disk or the index; the writes are `ingest`'s.
//!
//! YouTube often says nothing about the song itself, so the title tag is the video's title and the artist tag the
//! channel. [`suggest`] says what they should be, from what the file says and from who the library's other songs are
//! by. A wrong title is worse than an untidy one: it is `certain` only when the title itself proves it, and anything
//! that can be read two ways is left alone or only shown. Titles are read with `text`, like a lookup reads them.

mod known;
#[cfg(test)]
mod tests;
mod words;

pub use known::Known;

use crate::text::{self, fold, is_stand_in, key, name_key, parse_title, too_long, Artists, Kind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use words::{
  is_composer, is_no_song, is_part, is_plain_song, is_uploader, is_version, is_work, is_year, may_be_version, pieces,
  span, Cut, Piece, Sep, Video,
};

/// One song as its file says. All texts as read, without spaces around.
#[derive(Clone, Copy, Debug, Default)]
pub struct SongText<'a> {
  pub title: &'a str,
  pub artist: &'a str,
  pub album: &'a str,
  pub file_name: &'a str,
  /// It came from a link, so its title can be a video's and its artist a channel.
  pub from_link: bool,
}

/// What the title and the artist should be; one of them can be as it is.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct TitleFix {
  pub title: String,
  pub artist: String,
  /// False: the user should look at it first.
  pub certain: bool,
  /// Why, in plain words.
  pub reason: String,
  /// "A - B" by somebody who is neither, read the other way round: a title does not say which side sings. Nothing to
  /// show; only a lookup can tell.
  #[serde(skip)]
  pub other_way: Option<Names>,
}

/// A title and the artist that goes with it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
  pub title: String,
  pub artist: String,
}

/// What a song's title and artist may be, with another artist than its tag has: not certain, so the user or a lookup
/// has to say.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Offer {
  pub names: Names,
  /// [`TitleFix::other_way`].
  pub other_way: Option<Names>,
  pub reason: String,
}

const ARTIST_TWICE: &str = "The artist is in the title too.";
const VIDEO_WORDS: &str = "The title has words about the video.";
const CHANNEL: &str = "The artist is the name of a channel.";
const KNOWN_ARTIST: &str = "The title names an artist you have other songs of.";
const ORDER: &str = "The title looks like artist and song. The artist may only be a channel.";
const MORE_ARTISTS: &str = "The title names more artists than the song has.";

/// Songs of an artist that make it a known one, besides this song.
const KNOWN_FROM: usize = 2;
/// More words than this are no artist's name.
const NAME_WORDS: usize = 8;

/// What the song's title and artist should be; `None` when they are right, or when nothing certain enough can be said.
pub fn suggest(song: &SongText, known: &Known) -> Option<TitleFix> {
  let (title, artist) = (song.title.trim(), song.artist.trim());
  if title.is_empty() || too_long(title) || too_long(artist) {
    return None;
  }
  let s = Song {
    title,
    artist,
    known,
    from_link: song.from_link,
    named: named_by_details(song.file_name, title, artist),
    album: !song.album.trim().is_empty(),
    own: Own::of(artist),
  };
  let sure = s.without_video_words(title, false);
  let parted = s.part(&sure);
  if let Some(p) = parted.as_ref().filter(|p| p.certain) {
    return s.fix(p, sure != title);
  }
  if sure != title {
    return s.fix(&Parted::title_only(&sure, VIDEO_WORDS, true), false);
  }
  if let Some(p) = parted {
    return s.fix(&p, false);
  }
  if let Some(fix) = s.artist_only() {
    return Some(fix);
  }
  let left = s.without_video_words(title, true);
  if s.from_link && left != title {
    let p = s.part(&left).unwrap_or(Parted::title_only(&left, VIDEO_WORDS, false));
    return s.fix(&Parted { certain: false, ..p }, true);
  }
  None
}

/// The proposal for `song` that is not certain and names another artist, if there is one. Words about the video that
/// are certain to go are taken out of the title first, as a clean-up or a download does it: "Band - Song (Official
/// Video)" is "Band - Song", and that can be read.
pub fn offer(song: &SongText, known: &Known) -> Option<Offer> {
  let artist = song.artist.trim();
  let mut fix = suggest(song, known)?;
  if fix.certain && fix.artist == artist {
    let tidy = SongText {
      title: &fix.title,
      ..*song
    };
    fix = suggest(&tidy, known)?;
  }
  (!fix.certain && fix.artist != artist).then_some(Offer {
    names: Names {
      title: fix.title,
      artist: fix.artist,
    },
    other_way: fix.other_way,
    reason: fix.reason,
  })
}

/// The title's own words say that it is somebody's own version of a song, a cover or a karaoke track above all, or no
/// song at all: then the artist it names need not be who sings.
pub(crate) fn is_own_version(title: &str) -> bool {
  let read = parse_title(title);
  let own = |k: &Kind| matches!(k, Kind::Cover | Kind::Instrumental | Kind::DjMix | Kind::Speed);
  is_no_song(&read.base) || read.kinds.iter().any(own)
}

/// Who may be behind a channel's name, for a look at what they have recorded: "Juna Vale" of "Juna Vale Music",
/// "JunaValeVEVO" and "Juna Vale Covers". `None` when the name has nothing that could go. A guess, never a proposal.
pub(crate) fn singer_behind(artist: &str) -> Option<String> {
  let artist = artist.trim();
  if text::too_long(artist) {
    return None;
  }
  let endings = || [ENDINGS, MAYBE_ENDINGS, SINGER_ENDINGS].into_iter().flatten();
  let mut name = artist.to_string();
  loop {
    let cleaned = text::clean_channel(&name);
    let shorter = match cleaned != name {
      true => Some(cleaned),
      false => endings().find_map(|e| without_ending(&name, e)),
    };
    let Some(shorter) = shorter else { break };
    name = shorter.trim_end_matches([' ', '-', '|', ':']).to_string();
  }
  let name = split_words(&name);
  (name != artist && !is_stand_in(&name)).then_some(name)
}

/// The file is named "Title - Artist" after the tags, as a download with the song's own details is: then the title is
/// the song's and the artist is no channel. A long name may be cut.
fn named_by_details(file_name: &str, title: &str, artist: &str) -> bool {
  let stem = file_name.rsplit_once('.').map_or(file_name, |(stem, _)| stem);
  let (stem, title) = (key(stem), key(title));
  let whole = format!("{title}{}", key(artist));
  stem.len() > title.len() && stem.starts_with(&title) && whole.starts_with(&stem)
}

/// A title taken apart.
#[derive(Clone, Debug)]
struct Parted {
  title: String,
  /// `None`: the song's own, as [`Song::own_artist`] writes it.
  artist: Option<String>,
  certain: bool,
  why: &'static str,
  /// [`TitleFix::other_way`].
  other_way: Option<Names>,
}

impl Parted {
  fn title_only(title: &str, why: &'static str, certain: bool) -> Parted {
    Parted {
      title: title.to_string(),
      artist: None,
      certain,
      why,
      other_way: None,
    }
  }
}

/// What one side of a title is for the song's artist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
  /// Somebody else, or no name.
  Other,
  /// Somebody of the artist tag, but not the first; or the channel's name without a word that can be part of a name.
  Part,
  /// The first of the tag, and others whom the tag does not name.
  More,
  /// The artist, or the first of several.
  Own,
}

/// The artist tag, read as whose song it is.
struct Own {
  /// Without a channel's ending: "Band" of "BandVEVO".
  plain: String,
  /// The ending that went; a [`Ending::Maybe`] can be part of the name ("Harbour Music").
  ending: Ending,
  /// The first of the names, as a key.
  first: String,
  /// The names, also split where one name can be two ("Glass and Salt").
  names: BTreeSet<String>,
  loose: BTreeSet<String>,
  keys: BTreeSet<String>,
  maybe: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
  None,
  Sure,
  Maybe,
}

/// What channels add to a name, besides what `text::clean_channel` knows.
#[rustfmt::skip]
const ENDINGS: &[&str] = &[
  " Offiziell", " (Offiziell)", " Oficial", " (Oficial)", " Officiel", " Officielle", " Ufficiale", " Official Music",
  " Official YouTube Channel", " Official YouTube", "Official",
];
const MAYBE_ENDINGS: &[&str] = &[" Music", " TV", " Channel", " Records", " Band", " Musik", " Videos"];
/// What singers add to their own name besides. Nothing is proposed from these: they only say whom to ask about.
#[rustfmt::skip]
const SINGER_ENDINGS: &[&str] = &[
  " Covers", " Cover", " Sings", " Singer", " Vocals", " Songs", " Guitar", " Piano", " Acoustic", " Live", " Studio",
  "Covers", "Cover", "Sings", "Songs", "Guitar", "Piano", "Music", "Musik", "Channel", "TV", "Band",
];

/// `s` without `ending`, ASCII case ignored; `None` when it does not end so or too little would be left. An ending
/// without its space must start with a capital after a small letter: "Unofficial" is a word.
fn without_ending(s: &str, ending: &str) -> Option<String> {
  let at = s.len().checked_sub(ending.len())?;
  let (head, tail) = (s.get(..at)?, s.get(at..)?);
  let glued = !ending.starts_with(' ');
  let camel = head.ends_with(char::is_lowercase) && tail.starts_with(char::is_uppercase);
  let head = head.trim();
  let long = head.chars().count() > 1;
  (tail.eq_ignore_ascii_case(ending) && long && (!glued || camel || ending == "VEVO")).then(|| head.to_string())
}

/// The keys a name is compared by: with and without "The", spaces and accents do not count.
fn keys_of(name: &str) -> [String; 2] {
  [name_key(name), key(name)]
}

impl Own {
  fn of(artist: &str) -> Own {
    let cleaned = text::clean_channel(artist);
    let (plain, ending) = if cleaned != artist {
      (cleaned, Ending::Sure)
    } else if let Some(p) = ENDINGS.iter().find_map(|e| without_ending(artist, e)) {
      (p, Ending::Sure)
    } else if let Some(p) = MAYBE_ENDINGS.iter().find_map(|e| without_ending(artist, e)) {
      (p, Ending::Maybe)
    } else {
      (artist.to_string(), Ending::None)
    };
    let read = if ending == Ending::Maybe {
      artist
    } else {
      plain.as_str()
    };
    let parsed = Artists::parse(read);
    let keys = |names: &[String]| -> BTreeSet<String> {
      let all = names.iter().chain(&parsed.feats);
      all.map(|n| name_key(n)).collect()
    };
    let mut out = Own {
      first: name_key(parsed.lead()),
      names: keys(&parsed.main),
      loose: keys(&parsed.split),
      keys: BTreeSet::new(),
      maybe: BTreeSet::new(),
      plain,
      ending,
    };
    if !parsed.is_empty() {
      out.keys.extend(keys_of(artist));
      out.keys.extend(keys_of(&parsed.main_text));
      out.keys.extend(keys_of(&parsed.whole));
      // "TheBandVEVO" is "Band" too.
      if ending == Ending::Sure {
        out.keys.extend(keys_of(&split_words(&out.plain)));
      }
      let set = if ending == Ending::Maybe {
        &mut out.maybe
      } else {
        &mut out.keys
      };
      set.extend(keys_of(&out.plain));
    }
    out
  }

  /// Who `side` is, and the guests it names when the tag does not name them all.
  fn reads(&self, side: &str) -> (Is, Guests) {
    let parsed = Artists::parse(side);
    if self.keys.is_empty() || parsed.is_empty() || words::folded(side).iter().any(|w| w == "vs" || w == "versus") {
      return (Is::Other, Guests::default());
    }
    let guests = || {
      let mine = |n: &String| [&self.names, &self.loose].iter().any(|all| all.contains(&name_key(n)));
      match parsed.feats.iter().all(mine) {
        true => Guests::default(),
        false => Guests::of(side, &parsed),
      }
    };
    let main = keys_of(&parsed.main_text);
    if main.iter().chain(&keys_of(side)).any(|k| self.keys.contains(k)) {
      return (Is::Own, guests());
    }
    // "Guest feat. Other Remix" names a version, whoever is in it.
    if is_version(side) {
      return (Is::Other, Guests::default());
    }
    if main.iter().any(|k| self.maybe.contains(k)) {
      return (Is::Part, guests());
    }
    let sides: BTreeSet<String> = parsed.split.iter().map(|n| name_key(n)).collect();
    let all: BTreeSet<String> = parsed.split.iter().chain(&parsed.feats).map(|n| name_key(n)).collect();
    let is = match sides.contains(&self.first) {
      // Everybody, in any order and however they are joined.
      _ if all == self.loose => Is::Own,
      true if sides.is_subset(&self.names) => Is::Own,
      true => Is::More,
      // A second artist, or a piece of a name that can be two.
      false if sides.is_subset(&self.names) || sides.is_subset(&self.loose) => Is::Part,
      false => Is::Other,
    };
    (is, if is == Is::Own { guests() } else { Guests::default() })
  }
}

/// The guests an artist's side names.
#[derive(Clone, Debug, Default)]
struct Guests {
  /// As written there: "AC/DX", "Harlow & Pine" and "Orrin, The Maker" are one name each.
  text: String,
  /// Every name that can be read out of it, to compare by.
  keys: BTreeSet<String>,
}

impl Guests {
  fn of(side: &str, parsed: &Artists) -> Guests {
    Guests {
      text: text::feat_text(side),
      keys: parsed.feats.iter().map(|n| name_key(n)).collect(),
    }
  }

  /// `title` with the guests it does not name yet, and whether that is sure: not when it names only some of them.
  fn into_title(self, title: &str) -> (String, bool) {
    let title = title.trim();
    // Only what stands after "feat." or "with" names a guest: "Love Me" does not name Love.
    let said: BTreeSet<String> = parse_title(title).feats.iter().map(|n| name_key(n)).collect();
    match self.text.is_empty() || self.keys.is_subset(&said) {
      true => (title.to_string(), true),
      false => (format!("{title} (feat. {})", self.text), said.is_empty()),
    }
  }
}

/// Whether a text can be the song's title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fits {
  No,
  /// "Radio", "1987": a title, or a word about the version.
  Maybe,
  Yes,
}

/// Signs alone can be a title ("???"); nothing, or a bracket left over, cannot.
fn says(text: &str) -> bool {
  let sign = |c: char| matches!(c, '?' | '!' | '+' | '*' | '.' | '%' | '#' | '$' | '&');
  text.chars().any(|c| c.is_alphanumeric() || sign(c))
}

fn fits(side: &str) -> Fits {
  let w = words::folded(side);
  let first = w.first().map(String::as_str).unwrap_or_default();
  if !says(side) || FOLLOWS.contains(&first) || is_part(side) {
    return Fits::No;
  }
  let one_word = w.len() == 1 && (words::video(side) != Video::No || ONE_WORD.contains(&first));
  if one_word || is_year(side) {
    return Fits::Maybe;
  }
  if words::video(side) != Video::No {
    return Fits::No;
  }
  // What stands in brackets is about the version; the rest must be more than that.
  if !is_version(&parse_title(side).base) {
    return Fits::Yes;
  }
  let last = w.last().map(String::as_str).unwrap_or_default();
  match w.len() > 1 && SHOWN_LIVE.contains(&last) && !words::only_version_words(side) {
    true => Fits::Maybe,
    false => Fits::No,
  }
}

/// What starts with one of these is an addition to a title.
const FOLLOWS: &[&str] = &["feat", "ft", "featuring", "vs", "versus"];
/// Words about a version that are songs' names as well.
const ONE_WORD: &[&str] = &[
  "radio",
  "single",
  "stereo",
  "explicit",
  "clean",
  "recording",
  "original",
];
/// "Song Live": the song's name, then one of these.
const SHOWN_LIVE: &[&str] = &["live", "acoustic", "unplugged", "demo", "instrumental", "cover"];

struct Song<'a> {
  title: &'a str,
  artist: &'a str,
  known: &'a Known,
  from_link: bool,
  /// The file is named after the song's own details ([`named_by_details`]).
  named: bool,
  album: bool,
  own: Own,
}

impl Song<'_> {
  /// Never down to nothing, to an artist's name or to words about a version. A title that is another artist's name
  /// is one where the tag is a real artist; behind a channel's name it is who sings.
  fn without_video_words(&self, title: &str, doubtful: bool) -> String {
    let artist = |left: &str| pieces(left).len() == 1 && self.own.reads(left).0 == Is::Own;
    let real = self.known.songs(self.artist, self.artist) >= KNOWN_FROM;
    let channel = self.own.ending != Ending::None || self.by_uploader();
    let other = |left: &str| self.is_known(left) && !real && (channel || !doubtful);
    let keeps = |left: &str| says(left) && !words::only_version_words(left) && !artist(left) && !other(left);
    let cut = Cut {
      link: self.from_link,
      doubtful,
    };
    words::without_video_words(title, cut, &keeps)
  }

  /// The tag is a name only a channel has, also without its spaces ("NightlyLyrics").
  fn by_uploader(&self) -> bool {
    is_uploader(&split_words(self.artist))
  }

  /// The tags hold the song's own details, not a video's.
  fn detailed(&self) -> bool {
    self.named || self.album
  }

  fn is_known(&self, name: &str) -> bool {
    self.known.songs(name, self.artist) >= KNOWN_FROM
  }

  /// The title without the artist in it.
  fn part(&self, title: &str) -> Option<Parted> {
    let all = pieces(title);
    match all.as_slice() {
      [one] => self.part_quoted(one.text).or_else(|| self.part_colon(one.text)),
      [a, b] => self.part_two(a, b),
      _ => self.part_more(title, &all),
    }
  }

  /// Nothing is said about these, whoever they are by.
  fn out_of_reach(sides: &[&str]) -> bool {
    sides.iter().any(|s| is_composer(s)) || sides.iter().any(|s| is_work(s))
  }

  fn part_two(&self, a: &Piece, b: &Piece) -> Option<Parted> {
    if Self::out_of_reach(&[a.text, b.text]) {
      return None;
    }
    let (left, right) = (self.own.reads(a.text), self.own.reads(b.text));
    match (left.0, right.0) {
      (Is::Other, Is::Other) => self.part_unknown(a.text, b.text),
      (_, Is::Other) => self.part_own(left, a.text, b.text, true),
      (Is::Other, _) => self.part_own(right, b.text, a.text, false),
      // Both sides are the artist: the song is named after the band.
      _ => None,
    }
  }

  /// `name` is the artist's side (as `read` says), `title` the other one.
  fn part_own(&self, read: (Is, Guests), name: &str, title: &str, name_first: bool) -> Option<Parted> {
    let (is, guests) = read;
    let fit = fits(title);
    if fit == Fits::No {
      return None;
    }
    // "Song - Live" by a band called Live is a song of theirs or a live version; "Band - Reimagined" can be a version of
    // the song named after the band.
    let version = if name_first {
      may_be_version(title)
    } else {
      is_version(name)
    };
    let (title, told) = guests.into_title(title);
    // A title from the song's details that starts with the artist is the song's own ("Band - Some Cut" by Band, in
    // the file "Band - Some Cut - Band").
    let certain = is == Is::Own && fit == Fits::Yes && !version && told && !(self.named && name_first);
    if !certain && !self.from_link {
      return None;
    }
    let artist = match is {
      Is::Own => Some(self.own_artist(name)),
      Is::More => Some(self.joined(name)),
      _ if self.own.ending == Ending::Maybe => Some(self.written(name)),
      _ => None,
    };
    Some(Parted {
      title,
      artist,
      certain,
      why: if is == Is::More { MORE_ARTISTS } else { ARTIST_TWICE },
      other_way: None,
    })
  }

  /// The tag's own name, or one of its names, is somewhere in the title: the song can be theirs.
  fn names_tag(&self) -> bool {
    let (title, glued) = (format!(" {} ", fold(self.title)), key(self.title));
    let apart = split_words(self.artist);
    let channel = apart.rsplit_once(' ').map_or("", |(head, _)| head);
    let parsed = Artists::parse(self.artist);
    let all = [self.artist, self.own.plain.as_str(), channel].into_iter();
    let mut names = all.chain(parsed.split.iter().map(String::as_str));
    names.any(|n| {
      let (words, k) = (fold(n), key(n));
      !words.is_empty() && (title.contains(&format!(" {words} ")) || (k.len() > 3 && glued.contains(&k)))
    })
  }

  /// "A - B" by somebody who is neither.
  fn part_unknown(&self, a: &str, b: &str) -> Option<Parted> {
    let nobody = is_stand_in(a) || is_stand_in(b);
    if !self.from_link || nobody || is_own_version(self.title) {
      return None;
    }
    let count = |s: &str| {
      if self.is_name(s) {
        self.known.songs(&main_name(s), self.artist)
      } else {
        0
      }
    };
    let (left, right) = (count(a), count(b));
    let by = self.known.songs(self.artist, self.artist);
    let with_guests = |name: &str, song: &str| Guests::of(name, &Artists::parse(name)).into_title(song);
    let fix = |name: &str, song: &str, certain: bool, why| {
      let fit = fits(song);
      let (title, told) = with_guests(name, song);
      (fit != Fits::No).then(|| Parted {
        title,
        artist: Some(self.written(name)),
        certain: certain && told && fit == Fits::Yes,
        why,
        other_way: (self.is_name(song) && fits(name) == Fits::Yes).then(|| Names {
          title: with_guests(song, name).0,
          artist: self.written(song),
        }),
      })
    };
    match (left >= KNOWN_FROM, right >= KNOWN_FROM) {
      (true, false) if right == 0 => {
        // A tag that reads like a singer's name can be right: this may be their first song here, or their cover.
        let channel = by == 0 && !self.detailed() && self.by_uploader() && !self.names_tag();
        return fix(a, b, channel && is_plain_song(b), KNOWN_ARTIST);
      }
      // The usual order is "Artist - Song", and a name can be a song's title too.
      (false, true) if left == 0 => return fix(b, a, false, KNOWN_ARTIST),
      _ => {}
    }
    // The artist is a real one, or the details say whose song it is: the dash is something else's.
    if by >= KNOWN_FROM || self.detailed() {
      return None;
    }
    let (name, title) = if right > left { (b, a) } else { (a, b) };
    (self.is_name(name) && fits(title) == Fits::Yes).then(|| fix(name, title, false, ORDER))?
  }

  /// Three parts and more: only when all but the artist and one more are versions, and for "Band - Song | Some Label".
  fn part_more(&self, title: &str, all: &[Piece]) -> Option<Parted> {
    let texts: Vec<&str> = all.iter().map(|p| p.text).collect();
    if Self::out_of_reach(&texts) {
      return None;
    }
    let is: Vec<Is> = texts.iter().map(|t| self.own.reads(t).0).collect();
    let at = is.iter().position(|i| *i == Is::Own)?;
    let last = all.len() - 1;
    if is.iter().filter(|i| **i != Is::Other).count() != 1 || (at != 0 && at != last) {
      return None;
    }
    let rest = if at == 0 { &all[1..] } else { &all[..last] };
    let (song, tails) = (rest[0].text, &rest[1..]);
    if fits(song) != Fits::Yes {
      return None;
    }
    let guests = self.own.reads(texts[at]).1;
    let parted = |title: &str, certain: bool| {
      let (title, told) = guests.clone().into_title(title);
      Parted {
        title,
        artist: Some(self.own_artist(texts[at])),
        certain: certain && told,
        why: ARTIST_TWICE,
        other_way: None,
      }
    };
    if tails.iter().all(|t| is_version(t.text)) {
      let certain = !(at == 0 && (self.named || may_be_version(song)));
      return Some(parted(span(title, rest), certain)).filter(|p| p.certain || self.from_link);
    }
    let label = at == 0 && tails.iter().all(|t| t.sep == Sep::Bar) && !is_no_song(&parse_title(self.title).base);
    (label && self.from_link).then(|| parted(song, false))
  }

  /// `Band "Song"`, with any kind of quotes.
  fn part_quoted(&self, title: &str) -> Option<Parted> {
    let (head, song) = quoted_end(title)?;
    if Self::out_of_reach(&[head, song]) || fits(song) == Fits::No {
      return None;
    }
    let read = self.own.reads(head);
    match read.0 {
      Is::Other if self.is_name(head) && self.is_known(&main_name(head)) => self.part_unknown(head, song),
      Is::Other => None,
      _ => self.part_own(read, head, song, true),
    }
  }

  /// "Band: Song". A colon is in many real titles, so it is never certain.
  fn part_colon(&self, title: &str) -> Option<Parted> {
    let (head, song) = title.split_once(": ")?;
    let (head, song) = (head.trim(), song.trim());
    if !self.from_link || self.named || Self::out_of_reach(&[head, song]) {
      return None;
    }
    let read = self.own.reads(head);
    let parted = (read.0 == Is::Own).then(|| self.part_own(read, head, song, true))??;
    Some(Parted {
      certain: false,
      ..parted
    })
  }

  /// `side` can be an artist's name.
  fn is_name(&self, side: &str) -> bool {
    let w = words::folded(side);
    let letters = side.chars().any(char::is_alphabetic);
    let numbers = !letters && self.known.songs(side, self.artist) > 0;
    (letters || numbers)
      && w.len() <= NAME_WORDS
      && !is_stand_in(side)
      && !is_version(side)
      && !is_part(side)
      && words::video(side) == Video::No
      && !Artists::parse(side).is_empty()
  }

  /// The artist tag as it should be, when the title's `side` names the artist.
  fn own_artist(&self, side: &str) -> String {
    if self.own.ending != Ending::Sure {
      return self.artist.to_string();
    }
    let parsed = Artists::parse(side);
    // The title can spell out the channel's own name.
    let name = match key(&parsed.main_text) == key(self.artist) {
      true => self.own.plain.as_str(),
      false => parsed.main_text.as_str(),
    };
    if let Some(spelled) = self.known.spelling(name, self.artist) {
      return spelled;
    }
    // "Band Official" has its spaces; "TheBandVEVO" has none, so the title's own spelling is the better one.
    let same = keys_of(name).iter().any(|k| keys_of(&self.own.plain).contains(k));
    let glued = !self.own.plain.contains(' ') && name.contains(' ');
    let loud = !name.chars().any(char::is_lowercase) && self.own.plain.chars().any(char::is_lowercase);
    match same && !glued && (loud || self.own.plain.contains(' ')) {
      true => self.own.plain.clone(),
      false => name.to_string(),
    }
  }

  /// `side`'s artist as the library writes it, else as the title does.
  fn written(&self, side: &str) -> String {
    let name = main_name(side);
    self.known.spelling(&name, self.artist).unwrap_or(name)
  }

  /// Several artists the house way: commas between them. "&" and "and" can be part of a name and stay.
  fn joined(&self, side: &str) -> String {
    let name = main_name(side).replace(" x ", ", ").replace(" X ", ", ");
    let each = crate::index::artists::split_artists(&name);
    let each: Vec<String> = each.into_iter().map(|(n, _)| self.written(&n)).collect();
    each.join(", ")
  }

  /// Only the artist tag: a channel's name, while the title is right.
  fn artist_only(&self) -> Option<TitleFix> {
    let fix = |artist: String, certain| {
      (artist != self.artist).then(|| TitleFix {
        title: self.title.to_string(),
        artist,
        certain,
        reason: CHANNEL.to_string(),
        other_way: None,
      })
    };
    if self.own.ending == Ending::None || is_stand_in(&self.own.plain) {
      return None;
    }
    if self.own.ending == Ending::Maybe {
      let known = self.from_link && self.is_known(&self.own.plain) && self.known.songs(self.artist, self.artist) == 0;
      return known.then(|| fix(self.written(&self.own.plain), false))?;
    }
    if let Some(known) = self.known.unglued(&self.own.plain, self.artist) {
      return fix(known, true);
    }
    // "Official" can be a name's own word; nobody but a channel ends in VEVO or Topic.
    let channel = ["VEVO", " - Topic"]
      .iter()
      .any(|e| without_ending(self.artist, e).is_some());
    (channel || self.from_link).then(|| fix(split_words(&self.own.plain), false))?
  }

  /// The proposal for what was found; `None` when it is what the song says already.
  fn fix(&self, p: &Parted, video: bool) -> Option<TitleFix> {
    let title = p.title.trim();
    let artist = match &p.artist {
      Some(artist) => artist.trim().to_string(),
      // With a certain title only a certain artist goes along.
      None => match self.artist_only() {
        Some(alone) if alone.certain => alone.artist,
        _ => self.artist.to_string(),
      },
    };
    let cut = words::is_whole(self.title) && !words::is_whole(title);
    let same = title == self.title && artist == self.artist;
    if title.is_empty() || cut || same || too_long(title) || too_long(&artist) {
      return None;
    }
    let mut why = vec![p.why];
    if video && p.why != VIDEO_WORDS {
      why.push(VIDEO_WORDS);
    }
    if artist != self.artist && p.why == ARTIST_TWICE {
      why.push(CHANNEL);
    }
    Some(TitleFix {
      title: title.to_string(),
      artist,
      certain: p.certain,
      reason: why.join(" "),
      other_way: p.other_way.clone(),
    })
  }
}

/// The artist's name in a side, without its guests.
fn main_name(side: &str) -> String {
  let parsed = Artists::parse(side);
  match parsed.main_text.is_empty() {
    true => side.trim().to_string(),
    false => parsed.main_text,
  }
}

/// `Band "Song"`: what stands before the quotes, and in them. The quotes start after a space or a colon and end the title.
fn quoted_end(title: &str) -> Option<(&str, &str)> {
  let close = title.chars().next_back()?;
  let inner = &title[..title.len() - close.len_utf8()];
  let opens: Vec<char> = words::QUOTES
    .iter()
    .chain(&[('\'', '\'')])
    .filter(|q| q.1 == close)
    .map(|q| q.0)
    .collect();
  let mut before = None;
  let at = inner.char_indices().find(|(_, c)| {
    let apart = before
      .replace(*c)
      .is_some_and(|b: char| b.is_whitespace() || b == ':' || is_bracket(*c));
    apart && opens.contains(c)
  })?;
  let (head, song) = (title[..at.0].trim(), inner[at.0 + at.1.len_utf8()..].trim());
  let head = head.trim_end_matches([':', ',']).trim_end();
  (!head.is_empty() && !song.is_empty()).then_some((head, song))
}

/// Quotes that are no letter's neighbour by mistake: texts in these scripts have no spaces.
fn is_bracket(c: char) -> bool {
  matches!(c, '\u{300c}' | '\u{300e}')
}

/// "TheGlassMen" as "The Glass Men": a capital after a small letter starts a word.
fn split_words(name: &str) -> String {
  let mut out = String::with_capacity(name.len() + 2);
  let mut small = false;
  for c in name.chars() {
    if small && c.is_uppercase() && !name.contains(' ') {
      out.push(' ');
    }
    small = c.is_lowercase();
    out.push(c);
  }
  out
}
