//! The lossless tag write behind `tags::write`.
//!
//! lofty's generic `Tag` cannot hold everything a concrete tag holds, and saving one replaces the
//! concrete tag: freeform MP4 atoms (iTunSMPB, the gapless info), ID3v2 frames without an
//! `ItemKey` (PRIV, GEOB, described COMM) and FLAC PICTURE blocks were silently dropped. So each
//! format is edited through its concrete tag instead, and only the items behind the `TagSet` fields
//! are touched; every other item is carried over as the bytes the file held.
//!
//! Each write is checked twice, at the item level:
//! - before anything is written, the rebuilt tag is encoded in memory and every untouched item must
//!   come out byte-identical (else `Error::Refused`, file untouched): this catches what lofty would
//!   re-encode differently;
//! - after the write, the file is parsed again and every untouched item, the container structure
//!   and the audio bytes must equal the snapshot taken before (else `Error::Verify`).
//!
//! A field is edited only while Undo could bring its items back: the items the file holds for it must be the ones
//! this writer would make of the value the app read from them (`Format::exact`), since that value is all the
//! journal keeps. A year in a frame the app does not read, an album of another data type or a genre as a number is
//! refused.
//!
//! The snapshots come from small parsers here (MP4 boxes, ID3v2 frames, FLAC blocks, Ogg pages),
//! not from lofty, so a lofty parse that drops something cannot hide its own loss.

mod bytes;
pub(crate) mod clean;
mod id3;
mod mp4;
mod vorbis;

use crate::error::{Error, Result};
use crate::model::TagSet;
use bytes::Source;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::FileType;
use std::path::Path;

/// The editable fields, in `TagSet` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
  Title,
  Artist,
  Album,
  AlbumArtist,
  Genre,
  Year,
  Comment,
}

impl Field {
  /// The field's name in the words the app shows.
  fn plain(self) -> &'static str {
    match self {
      Field::Title => "title",
      Field::Artist => "artist",
      Field::Album => "album",
      Field::AlbumArtist => "album artist",
      Field::Genre => "genre",
      Field::Year => "year",
      Field::Comment => "comment",
    }
  }

  const ALL: [Field; 7] = [
    Field::Title,
    Field::Artist,
    Field::Album,
    Field::AlbumArtist,
    Field::Genre,
    Field::Year,
    Field::Comment,
  ];
}

/// The edit, resolved per field: `None` = untouched, `Some("")` = clear, else the trimmed value.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Wanted([Option<String>; 7]);

impl Wanted {
  fn new(changes: &TagSet) -> Self {
    let trimmed = |v: &Option<String>| v.as_deref().map(|s| s.trim().to_string());
    Wanted([
      trimmed(&changes.title),
      trimmed(&changes.artist),
      trimmed(&changes.album),
      trimmed(&changes.album_artist),
      trimmed(&changes.genre),
      trimmed(&changes.year),
      trimmed(&changes.comment),
    ])
  }

  /// The field is part of this edit (set or cleared).
  fn touches(&self, f: Field) -> bool {
    self.0[f as usize].is_some()
  }

  /// The value to write for `f`; `None` when the field is untouched or cleared.
  fn value(&self, f: Field) -> Option<&str> {
    self.0[f as usize].as_deref().filter(|v| !v.is_empty())
  }

  fn is_empty(&self) -> bool {
    self.0.iter().all(Option::is_none)
  }

  /// For a file without the tag the writer creates (an ID3v1-only MP3, a FLAC without comments):
  /// untouched fields start from what `tags::read` reported, so they keep their values once the
  /// new tag takes over. The seeded fields count as touched for the item check.
  fn seeded(mut self, path: &Path) -> Result<Self> {
    let r = super::read(path)?;
    let seen = [r.title, r.artist, r.album, r.album_artist, r.genre, r.year, r.comment];
    for (slot, value) in self.0.iter_mut().zip(seen) {
      if slot.is_none() && !value.is_empty() {
        *slot = Some(value);
      }
    }
    Ok(self)
  }
}

/// Which items are compared together, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
  /// Container structure and audio bytes: FLAC blocks, Ogg header packets and audio pages, the
  /// bytes around an ID3v2 tag, MP4 `mdat` payloads.
  Container,
  /// Tag items in file order: MP4 atoms, ID3v2 frames, Vorbis comments.
  Tag,
  /// Pictures, in their own order: lofty writes Vorbis pictures after the text comments.
  Picture,
  /// Compared only when both sides have it: an ID3v2 version or a Vorbis vendor string disappears
  /// with its tag when an edit clears the last item.
  Header,
}

/// One metadata item as the file stores it, reduced to a hash of its exact bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
  group: Group,
  /// The `TagSet` field the item belongs to; `None` for everything a write must never change.
  field: Option<Field>,
  /// Plain words for messages, e.g. "MP4 atom ----:com.apple.iTunes:iTunSMPB".
  label: String,
  len: u64,
  hash: [u8; 32],
}

impl Item {
  fn of(group: Group, field: Option<Field>, label: impl Into<String>, bytes: &[u8]) -> Self {
    Item {
      group,
      field,
      label: label.into(),
      len: bytes.len() as u64,
      hash: bytes::hash(bytes),
    }
  }

  /// A streamed region (audio), already hashed.
  fn hashed(label: impl Into<String>, len: u64, hash: [u8; 32]) -> Self {
    Item {
      group: Group::Container,
      field: None,
      label: label.into(),
      len,
      hash,
    }
  }
}

/// The first item, outside the fields `wanted` touches, that differs between two snapshots; the
/// message names it.
fn first_difference(before: &[Item], after: &[Item], wanted: &Wanted) -> Option<String> {
  first_difference_of(before, after, wanted).map(|(what, _)| what)
}

/// [`first_difference`], with the `TagSet` field of the item it names (`None` for an item outside
/// the fields, or for the container).
fn first_difference_of(before: &[Item], after: &[Item], wanted: &Wanted) -> Option<(String, Option<Field>)> {
  let kept = |items: &[Item], g: Group| -> Vec<Item> {
    items
      .iter()
      .filter(|i| i.group == g && !i.field.is_some_and(|f| wanted.touches(f)))
      .cloned()
      .collect()
  };
  for group in [Group::Container, Group::Tag, Group::Picture] {
    let (b, a) = (kept(before, group), kept(after, group));
    for i in 0..b.len().max(a.len()) {
      match (b.get(i), a.get(i)) {
        (Some(x), Some(y)) if x == y => {}
        (Some(x), Some(y)) if x.label == y.label => return Some((format!("{} changed", x.label), x.field)),
        (Some(x), _) if !a.contains(x) => return Some((format!("{} is missing", x.label), x.field)),
        (_, Some(y)) if !b.contains(y) => return Some((format!("{} was added", y.label), y.field)),
        (Some(x), _) => return Some((format!("{} moved", x.label), x.field)),
        (None, _) => return Some(("an item was added".into(), None)),
      }
    }
  }
  let header = |items: &[Item], label: &str| {
    items
      .iter()
      .find(|i| i.group == Group::Header && i.label == label)
      .cloned()
  };
  for b in before.iter().filter(|i| i.group == Group::Header) {
    if header(after, &b.label).is_some_and(|a| a != *b) {
      return Some((format!("{} changed", b.label), None));
    }
  }
  None
}

/// The format-specific writer for a file, chosen from its content (the extension only breaks ties).
#[derive(Clone, Copy, Debug)]
enum Format {
  Mp4,
  Id3(id3::Host),
  Flac,
  Ogg(vorbis::Codec),
}

impl Format {
  fn of(path: &Path) -> Result<Format> {
    let ft = super::probe(path)?;
    Ok(match ft {
      FileType::Mp4 => Format::Mp4,
      FileType::Mpeg | FileType::Aac => Format::Id3(id3::Host::Leading),
      FileType::Wav => Format::Id3(id3::Host::Riff),
      FileType::Aiff => Format::Id3(id3::Host::Aiff),
      FileType::Flac => Format::Flac,
      FileType::Vorbis => Format::Ogg(vorbis::Codec::Vorbis),
      FileType::Opus => Format::Ogg(vorbis::Codec::Opus),
      FileType::Speex => Format::Ogg(vorbis::Codec::Speex),
      other => {
        let ext = path
          .extension()
          .map(|e| e.to_string_lossy().to_lowercase())
          .unwrap_or_else(|| format!("{other:?}").to_lowercase());
        return Err(Error::Refused(format!(
          "the app cannot change tags in {ext} files yet, so nothing was changed"
        )));
      }
    })
  }

  /// The item snapshot of the file as it is on disk now.
  fn snapshot(self, path: &Path) -> Result<Vec<Item>> {
    Ok(match self {
      Format::Mp4 => mp4::parse(path)?.items(),
      Format::Id3(host) => id3::parse(path, host)?.items(),
      Format::Flac => vorbis::parse_flac(path)?.items(),
      Format::Ogg(codec) => vorbis::parse_ogg(path, codec)?.items(),
    })
  }

  /// Snapshot, then write; returns the snapshot taken before and the edit as applied (seeded).
  fn write(self, path: &Path, wanted: Wanted) -> Result<(Vec<Item>, Wanted)> {
    Ok(match self {
      Format::Mp4 => {
        let meta = mp4::parse(path)?;
        ensure_single(meta.several(&wanted))?;
        ensure_exact(path, &wanted, |f, v| meta.exact(f, v))?;
        (meta.items(), mp4::write(path, &meta, wanted)?)
      }
      Format::Id3(host) => {
        let meta = id3::parse(path, host)?;
        ensure_single(meta.several(&wanted))?;
        ensure_exact(path, &wanted, |f, v| meta.exact(f, v))?;
        (meta.items(), id3::write(path, &meta, wanted)?)
      }
      Format::Flac => {
        let meta = vorbis::parse_flac(path)?;
        ensure_single(meta.several(&wanted))?;
        ensure_exact(path, &wanted, |f, v| meta.exact(f, v))?;
        (meta.items(), vorbis::write_flac(path, &meta, wanted)?)
      }
      Format::Ogg(codec) => {
        let meta = vorbis::parse_ogg(path, codec)?;
        ensure_single(meta.several(&wanted))?;
        ensure_exact(path, &wanted, |f, v| meta.exact(f, v))?;
        (meta.items(), vorbis::write_ogg(path, &meta, codec, wanted)?)
      }
    })
  }

  /// Whether the items of each of `fields` are the ones the writer makes of the value the app read from them, so
  /// that writing that value again brings them back. Reads the tag alone.
  fn exact<const N: usize>(self, path: &Path, fields: [(Field, &str); N]) -> Result<[bool; N]> {
    let src = Source::skim(path)?;
    Ok(match self {
      Format::Mp4 => {
        let meta = mp4::parse_from(src)?;
        fields.map(|(f, v)| meta.exact(f, v))
      }
      Format::Id3(host) => {
        let meta = id3::parse_from(src, host)?;
        fields.map(|(f, v)| meta.exact(f, v))
      }
      Format::Flac => {
        let meta = vorbis::parse_flac_from(src)?;
        fields.map(|(f, v)| meta.exact(f, v))
      }
      Format::Ogg(codec) => {
        let meta = vorbis::parse_ogg_from(src, codec)?;
        fields.map(|(f, v)| meta.exact(f, v))
      }
    })
  }
}

/// Whether the year, the album and the genre of the file at `path` are held just as the app reads them (`read`). A
/// file the tag writer does not change at all holds nothing it could lose.
pub(super) fn found_fields_exact(path: &Path, read: &super::TagRead) -> Result<[bool; 3]> {
  let fields = [
    (Field::Year, read.year.as_str()),
    (Field::Album, &read.album),
    (Field::Genre, &read.genre),
  ];
  super::guarded(path, || match Format::of(path) {
    Ok(format) => match format.exact(path, fields) {
      Err(Error::Refused(_) | Error::Tag(_)) => Ok([true; 3]),
      exact => exact,
    },
    Err(Error::Refused(_)) => Ok([true; 3]),
    Err(e) => Err(e),
  })
}

/// `held` is the text the writer would make of `value`. A year, an album and a genre must be it to the letter; around
/// the other fields' text spaces may be lost, as the app has always trimmed them.
fn same_text(f: Field, held: &str, value: &str) -> bool {
  match f {
    Field::Year | Field::Album | Field::Genre => held == value,
    _ => held.trim() == value,
  }
}

/// See `tags::write`.
pub(super) fn write(path: &Path, changes: &TagSet) -> Result<()> {
  if std::fs::metadata(path)?.permissions().readonly() {
    return Err(Error::Refused("read-only file".into()));
  }
  let wanted = Wanted::new(changes);
  if wanted.is_empty() {
    return Ok(());
  }
  let format = Format::of(path)?;
  super::guarded(path, || {
    let (before, applied) = format.write(path, wanted)?;
    let after = format.snapshot(path)?;
    match first_difference(&before, &after, &applied) {
      Some(what) => Err(Error::Verify(format!("{what} after the tag write"))),
      None => Ok(()),
    }
  })
}

/// The pre-write check: `rebuilt` is the tag lofty is about to write, parsed back from memory.
/// The refusal names the field of the item that would change in plain words ("this file's genre
/// tag cannot be kept exactly"), the item itself only in the detail line.
fn ensure_kept(before: &[Item], rebuilt: &[Item], wanted: &Wanted) -> Result<()> {
  let Some((what, field)) = first_difference_of(before, rebuilt, wanted) else {
    return Ok(());
  };
  let plain = match field {
    Some(f) => format!(
      "this file's {} tag cannot be kept exactly, so nothing was changed",
      f.plain()
    ),
    None => "some of this file's other tags cannot be kept exactly, so nothing was changed".to_string(),
  };
  Err(Error::Refused(format!(
    "{plain}\n{what} in the rebuilt tag, so it cannot be kept byte-for-byte; nothing was written"
  )))
}

/// Refuses an edit of a field the file holds more than one value for (two ARTIST comments, a
/// multi-value TPE1, several ©ART data boxes): the journal keeps one value per field, so undo
/// could not give the others back. Nothing is written.
fn ensure_single(several: Option<Field>) -> Result<()> {
  match several {
    Some(f) => Err(Error::Refused(format!(
      "this file has several {} values; edit it in a tag editor so nothing is lost",
      f.plain()
    ))),
    None => Ok(()),
  }
}

/// Refuses an edit of a field whose items are not what the writer makes of the value read from them: the journal
/// keeps that value, so undo could not bring the items back. Nothing is written.
fn ensure_exact(path: &Path, wanted: &Wanted, exact: impl Fn(Field, &str) -> bool) -> Result<()> {
  let r = super::read(path)?;
  let read = [
    (Field::Title, &r.title),
    (Field::Artist, &r.artist),
    (Field::Album, &r.album),
    (Field::AlbumArtist, &r.album_artist),
    (Field::Genre, &r.genre),
    (Field::Year, &r.year),
  ];
  match read.iter().find(|(f, v)| wanted.touches(*f) && !exact(*f, v)) {
    Some((f, _)) => Err(Error::Refused(format!(
      "this file's {} is stored in a way that Undo could not put back exactly, so nothing was changed",
      f.plain()
    ))),
    None => Ok(()),
  }
}

/// The first field `wanted` touches for which `values(field)` is more than one.
fn crowded(wanted: &Wanted, values: impl Fn(Field) -> usize) -> Option<Field> {
  Field::ALL.into_iter().find(|&f| wanted.touches(f) && values(f) > 1)
}

/// lofty parses for the write path: no implicit conversions (`gnre` -> `©gen`, "3/12" track
/// numbers split), so what lofty hands back is what the file holds.
fn parse_options() -> ParseOptions {
  ParseOptions::new().implicit_conversions(false)
}

/// remove_others(false), respect_read_only(true), never lossy text ('?' for unencodable
/// characters), ID3v2.3 kept as 2.3.
fn write_options(id3v23: bool) -> WriteOptions {
  let mut options = WriteOptions::new().remove_others(false).respect_read_only(true);
  options = options.lossy_text_encoding(false);
  options = options.use_id3v23(id3v23);
  options.parse_options(parse_options())
}

/// The plain words of a refusal the writer cannot explain field by field.
const CANNOT_KEEP: &str = "this file's tags cannot be changed without losing something, so nothing was changed";

/// A refusal: a plain sentence for the report, then a newline and `why` (the technical detail the
/// write path keeps in the journal). Never a path: the file being written is a hidden temp copy.
fn refused(why: impl std::fmt::Display) -> Error {
  Error::Refused(format!("{CANNOT_KEEP}\n{why}"))
}

/// A lofty failure as `Error::Tag`, with its whole `source()` chain.
fn lofty_error(what: &str, e: &dyn std::error::Error) -> Error {
  Error::Tag(format!("{what}: {}", super::error_chain(e)))
}

#[cfg(test)]
mod tests;
