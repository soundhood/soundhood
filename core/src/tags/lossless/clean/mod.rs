//! Cleaning a song file: the extras a download leaves in it (a comment with the link, descriptions,
//! the encoder's name, a video category or a video's keywords as genre, ...) are found, and taken out when asked.
//!
//! The file is changed in place, byte by byte, never re-encoded: the chosen items go, the rest of the
//! tag closes up, and the room they took becomes the format's own padding (an MP4 `free` box, ID3v2
//! padding, a FLAC PADDING block, zeros after the Ogg comments). So the file keeps its size, and
//! every other byte, the audio above all, stays where it was. What to change is worked out as a
//! [`Recipe`]; turned round it builds the original back exactly, which is what Undo keeps.
//!
//! A cleaned copy is checked before it may replace the file ([`check`]): the item snapshot of the
//! tag writer (its own parsers, see `lossless`) must show every other item, the container and the
//! audio unchanged, and the tags read back must be the same apart from what was taken out. Which item
//! is an extra is decided in `rules`; an item no rule names is kept and reported as kept.
//!
//! MP4 / M4A, MP3 (ID3v2), FLAC, Ogg Vorbis, Opus and Speex are cleaned. An ID3v1 or APE tag beside an ID3v2
//! tag is left as it is. Anything else, and any file whose tag could not be changed this exactly, is
//! refused and left alone.

mod between;
mod id3;
mod mp4;
mod recipe;
mod rules;
mod vorbis;

pub(crate) use recipe::{Piece, Recipe};

use super::bytes::Source;
use super::{Format, Group, Item};
use crate::error::{Error, Result};
use crate::genres::{is_keyword_list, is_video_category, split_genres, SongNames};
use crate::tags::{self, TagRead};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// What a clean-up can take out of a song file.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CleanKind {
  /// The comment, often the link the song came from.
  Comment,
  /// Short and long descriptions, synopsis.
  Description,
  /// Web links in fields of their own.
  Link,
  /// The name and settings of the program that made the file.
  Encoder,
  /// Copyright lines and where, when and by whom a file was bought.
  Purchase,
  /// A genre that is only a video category ("Music", "People & Blogs").
  VideoGenre,
  /// A genre that is a list of a video's keywords (`genres::is_keyword_list`).
  KeywordGenre,
  /// Pictures besides the front cover.
  ExtraPicture,
  /// Other text outside the basics: keywords, TV and podcast fields.
  Text,
  /// Freeform fields nothing here knows.
  Other,
}

impl CleanKind {
  pub const ALL: [CleanKind; 10] = [
    CleanKind::Comment,
    CleanKind::Description,
    CleanKind::Link,
    CleanKind::Encoder,
    CleanKind::Purchase,
    CleanKind::VideoGenre,
    CleanKind::KeywordGenre,
    CleanKind::ExtraPicture,
    CleanKind::Text,
    CleanKind::Other,
  ];
}

/// One extra item of a file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Extra {
  pub kind: CleanKind,
  /// The item's own name: "©cmt", "TXXX:purl", "DESCRIPTION".
  pub name: String,
  /// What it says, on one line, cut short; empty when it is not text.
  pub text: String,
  /// The bytes the item takes in the file.
  pub bytes: u64,
}

impl Extra {
  fn for_journal(mut self) -> Extra {
    self.text = one_line(&self.text, JOURNAL_TEXT_MAX);
    self
  }
}

/// What [`analyse`] found in one file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
  pub extras: Vec<Extra>,
  /// Items no rule names, by name: they are kept.
  pub kept: Vec<String>,
}

/// The longest text an [`Extra`] carries.
const TEXT_MAX: usize = 120;
/// The same for a genre: whoever takes out a list of keywords sees all of it first, as it may hold a real genre
/// too. No real list comes near it.
const GENRE_TEXT_MAX: usize = 20_000;
/// The same for a genre on the journal's line, which must stay short. The bytes that go are kept beside it.
const JOURNAL_TEXT_MAX: usize = 600;

/// `text` on one line, cut to `max` characters.
fn one_line(text: &str, max: usize) -> String {
  let line = text
    .split(|c: char| c.is_control() || c.is_whitespace())
    .filter(|w| !w.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
  match line.char_indices().nth(max) {
    Some((at, _)) => format!("{}...", line[..at].trim_end()),
    None => line,
  }
}

/// Which part of a file's tag a candidate is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
  /// The whole item at this index.
  Item(usize),
  /// One part of it (a picture inside an MP4 cover atom).
  Part(usize, usize),
  /// A FLAC PICTURE block at this index.
  Block(usize),
}

/// An extra, where it is, and the label the item snapshot gives the item.
#[derive(Clone, Debug)]
struct Candidate {
  extra: Extra,
  label: String,
  target: Target,
}

impl Candidate {
  fn new(kind: CleanKind, name: &str, text: &str, bytes: u64, label: String, target: Target) -> Self {
    let max = if kind == CleanKind::VideoGenre {
      GENRE_TEXT_MAX
    } else {
      TEXT_MAX
    };
    Candidate {
      extra: Extra {
        kind,
        name: name.to_string(),
        text: one_line(text, max),
        bytes,
      },
      label,
      target,
    }
  }
}

/// Collects a file's extras; genres and pictures are judged together at the end.
#[derive(Default)]
struct Finder {
  found: Vec<Candidate>,
  kept: Vec<String>,
  /// Every genre item with its values, a [`CleanKind::VideoGenre`] until they are judged.
  genres: Vec<(Vec<String>, Candidate)>,
  /// A genre that is certainly a real one (a numeric one), or one that cannot be read.
  real_genre: bool,
  /// `(is the front cover, the picture)`, in file order.
  pictures: Vec<(bool, Candidate)>,
  /// A picture that cannot be read: then every picture is kept.
  unclear_picture: bool,
}

impl Finder {
  /// What the file's genre items are when none of them is a genre: they go together, or all stay. `song` reads the
  /// file's tags.
  fn genre_kind(&self, song: impl FnOnce() -> Option<TagRead>) -> Option<CleanKind> {
    let values: Vec<&String> = self.genres.iter().flat_map(|(values, _)| values).collect();
    let readable = self
      .genres
      .iter()
      .all(|(values, _)| !values.is_empty() && values.iter().all(|v| !v.trim().is_empty()));
    if self.real_genre || !readable || values.is_empty() {
      return None;
    }
    if values.iter().all(|v| is_video_category(v)) {
      return Some(CleanKind::VideoGenre);
    }
    // Few files have more than a genre or two: only those are read a second time.
    if values.iter().map(|v| split_genres(v).len()).sum::<usize>() < 3 {
      return None;
    }
    let tags = song().unwrap_or_default();
    let song = SongNames {
      title: &tags.title,
      artist: &tags.artist,
      album: &tags.album,
    };
    is_keyword_list(&values, &song).then_some(CleanKind::KeywordGenre)
  }

  fn finish(mut self, song: impl FnOnce() -> Option<TagRead>) -> (Vec<Candidate>, Vec<String>) {
    if let Some(kind) = self.genre_kind(song) {
      self.found.extend(self.genres.into_iter().map(|(_, mut c)| {
        c.extra.kind = kind;
        c
      }));
    }
    if !self.unclear_picture {
      // The same choice as `tags::cover_art`: the front cover, else the first picture.
      let cover = self.pictures.iter().position(|(front, _)| *front).unwrap_or(0);
      let rest = self.pictures.into_iter().enumerate().filter(|(i, _)| *i != cover);
      self.found.extend(rest.map(|(_, (_, c))| c));
    }
    (self.found, self.kept)
  }
}

/// What a format makes of the candidates chosen for removal.
struct Change {
  recipe: Recipe,
  /// Snapshot labels of the items that go, and of those that change (a cover atom losing a picture).
  gone: Vec<String>,
  changed: Vec<String>,
}

/// A file's tag as laid out on disk.
enum Layout {
  Mp4(mp4::Layout),
  Id3(id3::Layout),
  Flac(vorbis::FlacLayout),
  Ogg(vorbis::OggLayout),
}

impl Layout {
  /// Reads the tag's layout and the extras in it; the audio is not read.
  fn read(path: &Path, format: Format) -> Result<(Layout, Vec<Candidate>, Vec<String>)> {
    let mut src = Source::open(path)?;
    let mut finder = Finder::default();
    let layout = match format {
      Format::Mp4 => Layout::Mp4(mp4::read(&mut src, &mut finder)?),
      Format::Id3(super::id3::Host::Leading) => Layout::Id3(id3::read(&mut src, &mut finder)?),
      Format::Id3(_) => return Err(unsupported(path)),
      Format::Flac => Layout::Flac(vorbis::read_flac(&mut src, &mut finder)?),
      Format::Ogg(codec) => Layout::Ogg(vorbis::read_ogg(&mut src, codec, &mut finder)?),
    };
    let (found, kept) = finder.finish(|| tags::read(path).ok());
    Ok((layout, found, kept))
  }

  fn change(&self, src: &mut Source, chosen: &[Candidate]) -> Result<Change> {
    match self {
      Layout::Mp4(l) => l.change(src, chosen),
      Layout::Id3(l) => l.change(src, chosen),
      Layout::Flac(l) => l.change(src, chosen),
      Layout::Ogg(l) => l.change(src, chosen),
    }
  }
}

fn unsupported(path: &Path) -> Error {
  let ext = path
    .extension()
    .map(|e| e.to_string_lossy().to_lowercase())
    .unwrap_or_default();
  Error::Refused(format!("the app cannot clean {ext} files yet"))
}

/// A refusal: the plain sentence, then the technical detail for the journal.
fn refused(why: impl std::fmt::Display) -> Error {
  Error::Refused(format!("its other tags could not be kept exactly\n{why}"))
}

fn format_of(path: &Path) -> Result<Format> {
  Format::of(path).map_err(|e| match e {
    Error::Refused(_) => unsupported(path),
    e => e,
  })
}

/// The extras in the file at `path`. Reads only its tag, writes nothing.
pub(crate) fn analyse(path: &Path) -> Result<Analysis> {
  tags::guarded(path, || {
    let (_, found, kept) = Layout::read(path, format_of(path)?)?;
    Ok(Analysis {
      extras: found.into_iter().map(|c| c.extra).collect(),
      kept,
    })
  })
}

/// A clean-up of one file, worked out but not done.
pub(crate) struct Plan {
  format: Format,
  /// Builds the cleaned file from the file.
  pub recipe: Recipe,
  /// Builds the file back from the cleaned one.
  pub back: Recipe,
  /// What goes.
  pub extras: Vec<Extra>,
  gone: Vec<String>,
  changed: Vec<String>,
  before: Vec<Item>,
}

/// Works out the clean-up of `path` that takes out its extras of these kinds; `None` when it has none.
/// Refuses a file whose other items could not be checked one by one afterwards. Writes nothing.
pub(crate) fn plan(path: &Path, kinds: &[CleanKind]) -> Result<Option<Plan>> {
  tags::guarded(path, || {
    let format = format_of(path)?;
    let (layout, found, _) = Layout::read(path, format)?;
    let chosen: Vec<Candidate> = found.into_iter().filter(|c| kinds.contains(&c.extra.kind)).collect();
    if chosen.is_empty() {
      return Ok(None);
    }
    let before = format.snapshot(path).map_err(|e| match e {
      // The tag writer's refusals speak of changing tags; its detail line is kept for the journal.
      Error::Refused(m) => refused(m.split_once('\n').map_or(m.as_str(), |(_, detail)| detail)),
      e => e,
    })?;
    let mut src = Source::open(path)?;
    let Change { recipe, gone, changed } = layout.change(&mut src, &chosen)?;
    // What the check could not see go, it could not check (a tag the tag writer does not find).
    if let Some(unseen) = unseen(&before, gone.iter().chain(&changed)) {
      return Err(refused(format!("{unseen} is not where the check looks")));
    }
    if recipe.built_len() != src.len {
      return Err(Error::Verify("the cleaned file would not keep its size".into()));
    }
    let back = recipe.turned_round(&mut src)?;
    Ok(Some(Plan {
      format,
      recipe,
      back,
      extras: chosen.into_iter().map(|c| c.extra.for_journal()).collect(),
      gone,
      changed,
      before,
    }))
  })
}

/// The first label that `items` holds less often than it is named.
fn unseen<'a>(items: &[Item], labels: impl Iterator<Item = &'a String>) -> Option<&'a str> {
  let mut named: BTreeMap<&str, usize> = BTreeMap::new();
  for l in labels {
    *named.entry(l).or_default() += 1;
  }
  named
    .into_iter()
    .find(|(l, n)| items.iter().filter(|i| i.label == **l).count() < *n)
    .map(|(l, _)| l)
}

/// Checks the cleaned copy at `tmp` against the plan and the file's tags as they were (`before`).
/// `Some` = the copy is what was worked out, item by item, but the tags read back differ, and why: the
/// file itself reads that way without the items (a second ID3v2 tag with a comment of its own, a front
/// cover nothing can read), so it cannot be cleaned, whoever tries.
pub(crate) fn check(tmp: &Path, plan: &Plan, before: &TagRead) -> Result<Option<String>> {
  let after = tags::guarded(tmp, || plan.format.snapshot(tmp))?;
  if let Some(what) = only_removed(&plan.before, &after, &plan.gone, &plan.changed) {
    return Err(Error::Verify(format!("{what} in the cleaned copy")));
  }
  let read = tags::read(tmp)?;
  let had = |kind| plan.extras.iter().any(|e| e.kind == kind);
  let mut want = before.clone();
  if had(CleanKind::Comment) {
    want.comment = String::new();
  }
  if had(CleanKind::VideoGenre) || had(CleanKind::KeywordGenre) {
    want.genre = String::new();
    want.genres.clear();
  }
  // lofty works the bitrate out from sizes around the tag; it is no tag and not checked.
  want.bitrate = read.bitrate;
  Ok((read != want).then(|| format!("the tags read back differ: {read:?}, expected {want:?}")))
}

/// The first difference between two snapshots other than the items that were to go (`gone`) and
/// those that were to change (`changed`), both by label.
fn only_removed(before: &[Item], after: &[Item], gone: &[String], changed: &[String]) -> Option<String> {
  let count = |labels: &[String]| {
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for l in labels {
      *n.entry(l.clone()).or_default() += 1;
    }
    n
  };
  let (mut gone, mut changed) = (count(gone), count(changed));
  let take = |left: &mut BTreeMap<String, usize>, label: &str| match left.get_mut(label) {
    Some(n) if *n > 0 => {
      *n -= 1;
      true
    }
    _ => false,
  };
  for group in [Group::Container, Group::Tag, Group::Picture, Group::Header] {
    let of = |items: &[Item]| -> Vec<Item> { items.iter().filter(|i| i.group == group).cloned().collect() };
    let (b, a) = (of(before), of(after));
    let mut at = 0;
    for item in &b {
      match a.get(at) {
        Some(now) if now == item => at += 1,
        Some(now) if now.label == item.label && take(&mut changed, &item.label) => at += 1,
        _ if take(&mut gone, &item.label) => {}
        Some(now) if now.label == item.label => return Some(format!("{} changed", item.label)),
        _ => return Some(format!("{} is missing", item.label)),
      }
    }
    if let Some(extra) = a.get(at) {
      return Some(format!("{} was added", extra.label));
    }
  }
  let left = gone.into_iter().chain(changed).find(|(_, n)| *n > 0);
  left.map(|(label, _)| format!("{label} is still there"))
}

#[cfg(test)]
mod tests;
