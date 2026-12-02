//! Vorbis comments. FLAC: the chosen comments go, the VORBIS_COMMENT block closes up and a PADDING
//! block as long as what went follows it; an extra PICTURE block becomes a PADDING block in place.
//! Ogg Vorbis, Opus and Speex: the chosen comments go and as many zeros follow the comments inside
//! the same packet (padding by the Opus rules, skipped by every Vorbis reader), so the packet, its
//! pages and the audio pages keep their places; only the changed pages' checksums are new.

use super::super::bytes::{be24, be32, le32, syncsafe, Source};
use super::super::vorbis::Codec;
use super::recipe::{Edits, Piece, Recipe};
use super::rules::{self, Verdict};
use super::{refused, Candidate, Change, CleanKind, Finder, Target};
use crate::base64;
use crate::error::Result;

/// A comment list by its offsets in a buffer.
struct Comments {
  /// Where the 4-byte count is.
  count_at: usize,
  count: u32,
  /// `(start, end)` of each entry, its 4-byte length included.
  entries: Vec<(usize, usize)>,
  /// Where the list ends.
  end: usize,
}

fn comments(buf: &[u8], from: usize) -> Option<Comments> {
  let u32_at = |at: usize| buf.get(at..at.checked_add(4)?).map(le32);
  let count_at = from.checked_add(4)?.checked_add(u32_at(from)? as usize)?;
  let count = u32_at(count_at)?;
  let mut at = count_at + 4;
  let mut entries = Vec::new();
  for _ in 0..count {
    let end = at.checked_add(4)?.checked_add(u32_at(at)? as usize)?;
    if end > buf.len() {
      return None;
    }
    entries.push((at, end));
    at = end;
  }
  Some(Comments {
    count_at,
    count,
    entries,
    end: at,
  })
}

/// What becomes of each comment of the list. `kind` is the word the item snapshot uses for the format.
fn judge_comments(finder: &mut Finder, buf: &[u8], list: &Comments, kind: &str, flac: bool) {
  for (i, &(start, end)) in list.entries.iter().enumerate() {
    let raw = &buf[start + 4..end];
    let eq = raw.iter().position(|&b| b == b'=');
    let name = String::from_utf8_lossy(eq.map_or(raw, |e| &raw[..e])).into_owned();
    let value = eq.map_or(&[][..], |e| &raw[e + 1..]);
    let text = String::from_utf8_lossy(value).into_owned();
    let candidate = |what: CleanKind, text: &str| {
      Candidate::new(
        what,
        &name,
        text,
        (end - start) as u64,
        format!("the {kind} comment {name}"),
        Target::Item(i),
      )
    };
    if eq.is_none() {
      finder.kept.push(name.clone());
      continue;
    }
    if name.eq_ignore_ascii_case("METADATA_BLOCK_PICTURE") {
      // In a FLAC the pictures live in blocks of their own; such a comment is kept as it is.
      match Some(value).filter(|_| !flac).and_then(picture_comment) {
        Some(ty) => finder.pictures.push((ty == 3, candidate(CleanKind::ExtraPicture, ""))),
        None => finder.unclear_picture = true,
      }
      continue;
    }
    match rules::named(&name) {
      Verdict::Extra(what) => finder.found.push(candidate(what, &text)),
      Verdict::Genre => finder
        .genres
        .push((vec![text.clone()], candidate(CleanKind::VideoGenre, &text))),
      Verdict::Unsure => finder.kept.push(name.clone()),
      Verdict::Keep if name.eq_ignore_ascii_case("COVERART") => finder.unclear_picture = true,
      Verdict::Keep => {}
    }
  }
}

/// The picture type inside a METADATA_BLOCK_PICTURE comment; `None` when it cannot be read.
fn picture_comment(value: &[u8]) -> Option<u32> {
  let block = base64::decode(std::str::from_utf8(value).ok()?)?;
  block.get(..4).map(be32)
}

// ---- FLAC ----

pub(super) struct FlacLayout {
  comments: Option<CommentBlock>,
  pictures: Vec<Block>,
}

/// A metadata block: where its 4-byte header is, its first header byte, its content.
struct Block {
  at: u64,
  first: u8,
  len: u64,
}

struct CommentBlock {
  block: Block,
  list: Comments,
}

pub(super) fn read_flac(src: &mut Source, finder: &mut Finder) -> Result<FlacLayout> {
  let head = src.peek(0, 10)?;
  let mut pos = 0u64;
  if head.len() == 10 && &head[..3] == b"ID3" {
    let footer = if head[3] == 4 && head[5] & 0x10 != 0 { 10 } else { 0 };
    pos = 10 + u64::from(syncsafe(&head[6..10])) + footer;
    finder.kept.push("ID3v2 tag".into());
  }
  if src.read_at(pos, 4)? != b"fLaC" {
    return Err(src.malformed("no FLAC stream marker"));
  }
  pos += 4;
  let (mut found, mut pictures): (Option<CommentBlock>, Vec<Block>) = (None, Vec::new());
  loop {
    let h = src.read_at(pos, 4)?;
    let block = Block {
      at: pos,
      first: h[0],
      len: u64::from(be24(&h[1..4])),
    };
    let (last, ty, len) = (h[0] & 0x80 != 0, h[0] & 0x7f, block.len);
    match ty {
      4 if found.is_some() => return Err(refused("the file has more than one VORBIS_COMMENT block")),
      4 => {
        let body = src.read_at(pos + 4, len)?;
        let list = comments(&body, 0).ok_or_else(|| src.malformed("the VORBIS_COMMENT block is malformed"))?;
        judge_comments(finder, &body, &list, "FLAC", true);
        found = Some(CommentBlock { block, list });
      }
      6 => {
        let ty = src.peek(pos + 4, 4)?;
        let candidate = Candidate::new(
          CleanKind::ExtraPicture,
          "PICTURE",
          "",
          len + 4,
          "a FLAC PICTURE block".into(),
          Target::Block(pictures.len()),
        );
        if len < 32 || ty.len() < 4 {
          finder.unclear_picture = true;
        } else {
          finder.pictures.push((be32(&ty) == 3, candidate));
        }
        pictures.push(block);
      }
      _ => {}
    }
    pos += 4 + len;
    if last {
      break;
    }
  }
  Ok(FlacLayout {
    comments: found,
    pictures,
  })
}

impl FlacLayout {
  pub(super) fn change(&self, src: &mut Source, chosen: &[Candidate]) -> Result<Change> {
    let mut edits = Edits::default();
    let mut gone = Vec::new();
    for c in chosen {
      if let Target::Block(i) = c.target {
        let b = &self.pictures[i];
        // A PADDING block of the same length, in the same place.
        edits.replace(b.at, b.at + 1, vec![(b.first & 0x80) | 1]);
        edits.replace(b.at + 4, b.at + 4 + b.len, vec![0; b.len as usize]);
        gone.push(c.label.clone());
      }
    }
    if let Some(CommentBlock { block, list }) = &self.comments {
      let body = block.at + 4;
      let mut removed = 0u64;
      let mut left = list.count;
      for (i, &(start, end)) in list.entries.iter().enumerate() {
        let Some(c) = chosen.iter().find(|c| c.target == Target::Item(i)) else {
          continue;
        };
        edits.remove(body + start as u64, body + end as u64);
        removed += (end - start) as u64;
        left -= 1;
        gone.push(c.label.clone());
      }
      if removed > 0 {
        // An entry is at least the 4 bytes of its length: room for the PADDING block's header.
        let len = |n: u64| (n as u32).to_be_bytes()[1..].to_vec();
        edits.replace(block.at, block.at + 1, vec![block.first & 0x7f]);
        edits.replace(block.at + 1, block.at + 4, len(block.len - removed));
        let count_at = body + list.count_at as u64;
        edits.replace(count_at, count_at + 4, left.to_le_bytes().to_vec());
        let mut pad = vec![(block.first & 0x80) | 1];
        pad.extend(len(removed - 4));
        pad.resize(removed as usize, 0);
        edits.insert(body + block.len, pad);
      }
    }
    Ok(Change {
      recipe: edits.recipe(src.len)?,
      gone,
      changed: Vec::new(),
    })
  }
}

// ---- Ogg ----

pub(super) struct OggLayout {
  list: Comments,
  /// The comment packet, whole.
  packet: Vec<u8>,
  /// The packet's stretches in the file, in order.
  stretches: Vec<Stretch>,
  /// The pages that hold any of it.
  pages: Vec<Page>,
}

/// `len` bytes of the comment packet at `at` in the file, from offset `from` in the packet.
#[derive(Clone, Copy)]
struct Stretch {
  at: u64,
  from: u64,
  len: u64,
}

#[derive(Clone, Copy)]
struct Page {
  at: u64,
  end: u64,
}

/// Where a page's checksum is in its header.
const CRC_AT: u64 = 22;

pub(super) fn read_ogg(src: &mut Source, codec: Codec, finder: &mut Finder) -> Result<OggLayout> {
  let (mut stretches, mut pages) = (Vec::new(), Vec::new());
  let mut packet = Vec::new();
  // Packet 0 is the identification header, packet 1 the comments.
  let (mut number, mut serial) = (0usize, None);
  let mut pos = 0u64;
  while number < 2 {
    let h = src.read_at(pos, 27)?;
    if &h[..4] != b"OggS" || h[4] != 0 {
      return Err(src.malformed(format!("no Ogg page at offset {pos}")));
    }
    if *serial.get_or_insert(le32(&h[14..18])) != le32(&h[14..18]) {
      return Err(refused("an Ogg file with more than one stream is not cleaned"));
    }
    let lacing = src.read_at(pos + 27, u64::from(h[26]))?;
    let mut at = pos + 27 + u64::from(h[26]);
    let end = at + lacing.iter().map(|&l| u64::from(l)).sum::<u64>();
    // The packet's part of a page is one stretch.
    let mut part: Option<(u64, u64)> = None;
    for &l in &lacing {
      if number == 1 && l > 0 {
        part.get_or_insert((at, 0)).1 += u64::from(l);
      }
      at += u64::from(l);
      if l < 255 {
        number += 1;
      }
    }
    if let Some((at, len)) = part {
      let from = packet.len() as u64;
      packet.extend(src.read_at(at, len)?);
      stretches.push(Stretch { at, from, len });
      pages.push(Page { at: pos, end });
    }
    pos = end;
  }
  let signature: &[u8] = match codec {
    Codec::Vorbis => b"\x03vorbis",
    Codec::Opus => b"OpusTags",
    Codec::Speex => b"",
  };
  let list = Some(&packet)
    .filter(|p| p.starts_with(signature))
    .and_then(|p| comments(p, signature.len()))
    .ok_or_else(|| src.malformed("the Ogg comment header is malformed"))?;
  judge_comments(finder, &packet, &list, "Ogg", false);
  let rest = &packet[list.end..];
  // Opus: data after the comments is padding unless its first bit says to keep it; then nothing
  // may be added after it. Vorbis: the framing bit has to be there.
  let fits = match codec {
    Codec::Opus => rest.first().is_none_or(|b| b & 1 == 0),
    Codec::Vorbis => rest.first().is_some_and(|b| b & 1 == 1),
    Codec::Speex => true,
  };
  if !fits {
    return Err(refused("the data after the Ogg comments leaves no room for padding"));
  }
  Ok(OggLayout {
    list,
    packet,
    stretches,
    pages,
  })
}

impl OggLayout {
  pub(super) fn change(&self, src: &mut Source, chosen: &[Candidate]) -> Result<Change> {
    // The new packet, as stretches of the old one (by packet offset) and new bytes.
    let mut edits = Edits::default();
    let mut gone = Vec::new();
    let mut removed = 0usize;
    let mut left = self.list.count;
    for (i, &(start, end)) in self.list.entries.iter().enumerate() {
      let Some(c) = chosen.iter().find(|c| c.target == Target::Item(i)) else {
        continue;
      };
      edits.remove(start as u64, end as u64);
      removed += end - start;
      left -= 1;
      gone.push(c.label.clone());
    }
    let count_at = self.list.count_at as u64;
    edits.replace(count_at, count_at + 4, left.to_le_bytes().to_vec());
    edits.insert(self.packet.len() as u64, vec![0; removed]);
    let packet = edits.recipe(self.packet.len() as u64)?;
    let mut bytes = Vec::new();
    packet.build(&mut std::io::Cursor::new(&self.packet), &mut bytes)?;

    // The file: every stretch of the packet gets its part of the new one, and each page a checksum.
    let mut recipe = Recipe::default();
    let mut at = 0u64;
    for page in &self.pages {
      recipe.keep(at, page.at + CRC_AT - at);
      let mut raw = src.read_at(page.at, page.end - page.at)?;
      raw[CRC_AT as usize..CRC_AT as usize + 4].fill(0);
      for s in self.stretches.iter().filter(|s| page.at < s.at && s.at < page.end) {
        let (from, to) = ((s.at - page.at) as usize, (s.at - page.at + s.len) as usize);
        raw[from..to].copy_from_slice(&bytes[s.from as usize..(s.from + s.len) as usize]);
      }
      recipe.data(&crc(&raw).to_le_bytes());
      at = page.at + CRC_AT + 4;
      for s in self.stretches.iter().filter(|s| page.at < s.at && s.at < page.end) {
        recipe.keep(at, s.at - at);
        self.cut(&packet, s.from, s.len, &mut recipe);
        at = s.at + s.len;
      }
    }
    recipe.keep(at, src.len - at);
    Ok(Change {
      recipe,
      gone,
      changed: Vec::new(),
    })
  }

  /// The bytes `from..from + len` of the new packet, as pieces of the file.
  fn cut(&self, packet: &Recipe, from: u64, len: u64, out: &mut Recipe) {
    let (end, mut pos) = (from + len, 0u64);
    for p in &packet.0 {
      let n = match p {
        Piece::Keep { len, .. } => *len,
        Piece::Data(d) => d.len() as u64,
      };
      let (a, b) = (from.max(pos), end.min(pos + n));
      if a < b {
        match p {
          Piece::Data(d) => out.data(&d[(a - pos) as usize..(b - pos) as usize]),
          Piece::Keep { at, .. } => self.in_file(at + (a - pos), b - a, out),
        }
      }
      pos += n;
    }
  }

  /// The bytes `from..from + len` of the packet as the file holds them.
  fn in_file(&self, from: u64, len: u64, out: &mut Recipe) {
    let end = from + len;
    for s in &self.stretches {
      let (a, b) = (from.max(s.from), end.min(s.from + s.len));
      if a < b {
        out.keep(s.at + (a - s.from), b - a);
      }
    }
  }
}

/// The Ogg page checksum (CRC-32, polynomial 0x04c11db7, no reflection, no inversion).
fn crc(bytes: &[u8]) -> u32 {
  let mut crc = 0u32;
  for &b in bytes {
    crc ^= u32::from(b) << 24;
    for _ in 0..8 {
      crc = if crc & 0x8000_0000 != 0 {
        (crc << 1) ^ 0x04c1_1db7
      } else {
        crc << 1
      };
    }
  }
  crc
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::Path;

  #[test]
  fn the_page_checksum_is_the_one_encoders_write() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/audio/tone.ogg");
    let mut src = Source::open(&path).unwrap();
    let h = src.read_at(0, 27).unwrap();
    let lacing = src.read_at(27, u64::from(h[26])).unwrap();
    let len = 27 + u64::from(h[26]) + lacing.iter().map(|&l| u64::from(l)).sum::<u64>();
    let mut page = src.read_at(0, len).unwrap();
    let stored = le32(&page[22..26]);
    page[22..26].fill(0);
    assert_eq!(crc(&page), stored);
  }

  #[test]
  fn a_comment_list_that_lies_about_its_size_is_refused() {
    let mut buf = 3u32.to_le_bytes().to_vec();
    buf.extend_from_slice(b"enc");
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&9u32.to_le_bytes());
    buf.extend_from_slice(b"TITLE=abc");
    let list = comments(&buf, 0).unwrap();
    assert_eq!((list.count_at, list.count, list.end), (7, 1, buf.len()));
    assert_eq!(list.entries, [(11, buf.len())]);
    assert!(comments(&buf[..buf.len() - 1], 0).is_none());
    buf[11..15].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(comments(&buf, 0).is_none());
  }
}
