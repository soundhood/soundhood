//! ID3v2.3 and 2.4 at the start of an MP3 or ADTS AAC file. The chosen frames go, the rest of the tag
//! closes up, and as many zeros are added to the tag's padding: the audio stays where it was. An
//! ID3v1 or APE tag is left as it is. A tag whose padding or frames are not plain (ID3v2.2, an
//! unsynchronised tag, an extended header, a footer) is refused.

use super::super::bytes::{be16, syncsafe, Source};
use super::super::id3::{empty_description, frame_content, frame_size, valid_id};
use super::recipe::Edits;
use super::rules::{self, Verdict};
use super::{refused, Candidate, Change, CleanKind, Finder, Target};
use crate::error::{Error, Result};

/// The frames of the tag, by their place in the file.
pub(super) struct Layout {
  frames: Vec<FrameAt>,
  end: u64,
}

struct FrameAt {
  id: String,
  start: u64,
  end: u64,
}

pub(super) fn read(src: &mut Source, finder: &mut Finder) -> Result<Layout> {
  note_other_tags(src, finder)?;
  let none = Layout {
    frames: Vec::new(),
    end: 0,
  };
  let head = src.peek(0, 10)?;
  if head.len() < 10 || &head[..3] != b"ID3" {
    return Ok(none);
  }
  let (major, flags) = (head[3], head[5]);
  if !matches!(major, 3 | 4) {
    return Err(refused(format!("an ID3v2.{major} tag is not cleaned")));
  }
  if flags & 0x80 != 0 {
    return Err(refused("an unsynchronised ID3v2 tag is not cleaned"));
  }
  if flags & 0x40 != 0 {
    return Err(refused("an ID3v2 tag with an extended header is not cleaned"));
  }
  if major == 4 && flags & 0x10 != 0 {
    return Err(refused("an ID3v2 tag with a footer is not cleaned"));
  }
  let size = u64::from(syncsafe(&head[6..10]));
  let body = src.read_at(10, size)?;
  let mut frames = Vec::new();
  let mut pos = 0usize;
  while pos + 10 <= body.len() && body[pos] != 0 {
    if !valid_id(&body[pos..pos + 4]) {
      return Err(src.malformed(format!("unreadable data at offset {pos} of the ID3v2 tag")));
    }
    let id = String::from_utf8_lossy(&body[pos..pos + 4]).into_owned();
    let start = pos + 10;
    let end = start
      .checked_add(frame_size(&body, pos, major))
      .filter(|&e| e <= body.len())
      .ok_or_else(|| src.malformed(format!("the ID3v2 frame {id} is larger than the tag")))?;
    let content = frame_content(major, &id, be16(&body[pos + 8..]), &body[start..end])
      .ok()
      .map(|(_, content)| content);
    judge(finder, &id, content.as_deref(), frames.len(), (end - pos) as u64);
    frames.push(FrameAt {
      id,
      start: 10 + pos as u64,
      end: 10 + end as u64,
    });
    pos = end;
  }
  // What follows the frames must be padding: anything else would move.
  if body[pos..].iter().any(|&b| b != 0) {
    return Err(refused("the padding of the ID3v2 tag holds data"));
  }
  Ok(Layout { frames, end: 10 + size })
}

/// An ID3v1 or APE tag is kept as it is, and said so.
fn note_other_tags(src: &mut Source, finder: &mut Finder) -> Result<()> {
  let v1 = src.len >= 128 && src.read_at(src.len - 128, 3)? == b"TAG";
  if v1 {
    finder.kept.push("ID3v1 tag".into());
  }
  let end = src.len - if v1 { 128 } else { 0 };
  if end >= 32 && src.read_at(end - 32, 8)? == b"APETAGEX" {
    finder.kept.push("APE tag".into());
  }
  Ok(())
}

/// What becomes of one frame; `content` is `None` when it cannot be read (compressed, encrypted).
fn judge(finder: &mut Finder, id: &str, content: Option<&[u8]>, index: usize, bytes: u64) {
  let about = content.and_then(|c| described(id, c));
  let text = content.map(|c| text_of(id, c)).unwrap_or_default();
  let name = match &about {
    Some(d) if !d.is_empty() && id != "APIC" => format!("{id}:{d}"),
    _ => id.to_string(),
  };
  let candidate = |kind: CleanKind| {
    Candidate::new(
      kind,
      &name,
      &text,
      bytes,
      format!("ID3v2 frame {id}"),
      Target::Item(index),
    )
  };
  match rules::id3_frame(id, about.as_deref()) {
    Verdict::Extra(kind) => finder.found.push(candidate(kind)),
    Verdict::Unsure => finder.kept.push(name.clone()),
    Verdict::Genre => match content {
      Some(c) => finder
        .genres
        .push((genre_values(id, c), candidate(CleanKind::VideoGenre))),
      None => finder.real_genre = true,
    },
    Verdict::Keep if id == "APIC" => match content.and_then(picture_type) {
      Some(ty) => finder.pictures.push((ty == 3, candidate(CleanKind::ExtraPicture))),
      None => finder.unclear_picture = true,
    },
    Verdict::Keep => {}
  }
}

/// `text` in an ID3v2 encoding; `None` for an encoding that does not exist.
fn decode(encoding: u8, text: &[u8]) -> Option<String> {
  let units = |t: &[u8], big: bool| -> String {
    let u: Vec<u16> = t
      .chunks_exact(2)
      .map(|c| {
        if big {
          u16::from_be_bytes([c[0], c[1]])
        } else {
          u16::from_le_bytes([c[0], c[1]])
        }
      })
      .collect();
    String::from_utf16_lossy(&u)
  };
  Some(match encoding {
    0 => text.iter().map(|&b| b as char).collect(),
    1 if text.starts_with(&[0xfe, 0xff]) => units(&text[2..], true),
    1 if text.starts_with(&[0xff, 0xfe]) => units(&text[2..], false),
    1 => units(text, false),
    2 => units(text, true),
    3 => String::from_utf8_lossy(text).into_owned(),
    _ => return None,
  })
}

/// `bytes` up to its terminator in this encoding, and what follows it.
fn split(encoding: u8, bytes: &[u8]) -> (&[u8], &[u8]) {
  let width = if matches!(encoding, 1 | 2) { 2 } else { 1 };
  let at = bytes
    .chunks_exact(width)
    .position(|c| c.iter().all(|&b| b == 0))
    .map(|i| i * width);
  match at {
    Some(i) => (&bytes[..i], &bytes[i + width..]),
    None => (bytes, &[]),
  }
}

/// The description of a COMM, TXXX or WXXX frame, the owner of a PRIV frame.
fn described(id: &str, content: &[u8]) -> Option<String> {
  match id {
    // The tag writer's own test first: a plain comment is the same one to both.
    "COMM" if empty_description(content) => Some(String::new()),
    "COMM" => decode(*content.first()?, split(content[0], content.get(4..)?).0),
    "TXXX" | "WXXX" => decode(*content.first()?, split(content[0], &content[1..]).0),
    "PRIV" => decode(0, split(0, content).0),
    _ => None,
  }
}

/// What a frame says, for the report.
fn text_of(id: &str, content: &[u8]) -> String {
  let Some((&encoding, rest)) = content.split_first() else {
    return String::new();
  };
  let shown = match id {
    "COMM" | "USER" if rest.len() >= 3 => {
      let body = if id == "COMM" {
        split(encoding, &rest[3..]).1
      } else {
        &rest[3..]
      };
      decode(encoding, body)
    }
    "TXXX" => decode(encoding, split(encoding, rest).1),
    "WXXX" => link(split(encoding, rest).1),
    _ if id.starts_with('W') => link(content),
    _ if id.starts_with('T') => decode(encoding, rest),
    _ => None,
  };
  shown.unwrap_or_default().replace('\0', " ")
}

/// A link is Latin-1 by the standard; some programs write it as UTF-16 all the same.
fn link(bytes: &[u8]) -> Option<String> {
  let wide = bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]);
  decode(u8::from(wide), bytes)
}

/// The values of a genre frame.
fn genre_values(id: &str, content: &[u8]) -> Vec<String> {
  if id == "TXXX" {
    return vec![text_of(id, content)];
  }
  let Some((&encoding, rest)) = content.split_first() else {
    return Vec::new();
  };
  let text = decode(encoding, rest).unwrap_or_default();
  let text = text.trim_end_matches('\0');
  text
    .split('\0')
    .map(|v| v.trim_start_matches('\u{feff}').to_string())
    .collect()
}

/// The picture type of an APIC frame; `None` when it cannot be read, or is a link to a picture.
fn picture_type(content: &[u8]) -> Option<u8> {
  let (mime, rest) = split(0, content.get(1..)?);
  if mime == b"-->" || *content.first()? > 3 {
    return None;
  }
  let ty = *rest.first()?;
  let (_, picture) = split(content[0], &rest[1..]);
  (!picture.is_empty()).then_some(ty)
}

impl Layout {
  pub(super) fn change(&self, src: &mut Source, chosen: &[Candidate]) -> Result<Change> {
    if chosen.len() >= self.frames.len() {
      return Err(Error::Refused("its tag holds nothing else".into()));
    }
    let mut edits = Edits::default();
    let mut gone = Vec::new();
    let mut removed = 0u64;
    for (i, frame) in self.frames.iter().enumerate() {
      if chosen.iter().any(|c| c.target == Target::Item(i)) {
        edits.remove(frame.start, frame.end);
        removed += frame.end - frame.start;
        gone.push(format!("ID3v2 frame {}", frame.id));
      }
    }
    edits.insert(self.end, vec![0; removed as usize]);
    Ok(Change {
      recipe: edits.recipe(src.len)?,
      gone,
      changed: Vec::new(),
    })
  }
}
