//! MP4: the `moov.udta.meta.ilst` atoms. The chosen atoms go, the rest of the `ilst` closes up, and
//! a `free` box as long as what went follows it inside `meta`: no other box moves or changes size,
//! so no chunk offset does either.

use super::super::bytes::{be24, be32, be64, Source};
use super::super::mp4::{atom_label, children, fourcc, freeform_names, BoxRef, FREEFORM};
use super::recipe::Edits;
use super::rules::{self, Verdict};
use super::{refused, Candidate, Change, CleanKind, Finder, Target};
use crate::error::{Error, Result};

/// The `ilst` as laid out in the file; every offset counts from the start of the file.
pub(super) struct Layout {
  ilst: Option<Ilst>,
}

struct Ilst {
  size: SizeField,
  len: u64,
  end: u64,
  atoms: Vec<AtomAt>,
}

/// A box's size field: where it is and how wide.
#[derive(Clone, Copy)]
enum SizeField {
  Short(u64),
  Long(u64),
  /// Size 0: the box runs to the end of what holds it.
  Open,
}

impl SizeField {
  /// Of the box that starts with `head` at `pos`.
  fn of(head: &[u8], pos: u64) -> SizeField {
    match be32(head) {
      0 => SizeField::Open,
      1 => SizeField::Long(pos + 8),
      _ => SizeField::Short(pos),
    }
  }

  /// The edit that sets the size to `size`.
  fn set(self, edits: &mut Edits, size: u64) -> Result<()> {
    match self {
      SizeField::Open => return Err(refused("a box of the tag has no size of its own")),
      SizeField::Long(at) => edits.replace(at, at + 8, size.to_be_bytes().to_vec()),
      SizeField::Short(at) => {
        let size = u32::try_from(size).map_err(|_| refused("a box of the tag is too large"))?;
        edits.replace(at, at + 4, size.to_be_bytes().to_vec());
      }
    }
    Ok(())
  }
}

struct AtomAt {
  size: SizeField,
  start: u64,
  end: u64,
  label: String,
  /// Its `data` boxes.
  data: Vec<(u64, u64)>,
}

pub(super) fn read(src: &mut Source, finder: &mut Finder) -> Result<Layout> {
  let mut moov = None;
  let mut pos = 0u64;
  while pos + 8 <= src.len {
    let head = src.read_at(pos, 8)?;
    let (header, size) = match be32(&head) {
      0 => (8, src.len - pos),
      1 => (16, be64(&src.read_at(pos + 8, 8)?)),
      n => (8, u64::from(n)),
    };
    if size < header || pos.checked_add(size).is_none_or(|e| e > src.len) {
      return Err(src.malformed(format!("the box at {pos} has an impossible size")));
    }
    if &head[4..8] == b"moov" {
      if moov.is_some() {
        return Err(refused("the file has more than one moov box"));
      }
      moov = Some((pos, src.read_at(pos, size)?));
    }
    pos += size;
  }
  let (at, moov) = moov.ok_or_else(|| src.malformed("no moov box"))?;
  let bad = |e: String| Error::Tag(e);
  let header = if be32(&moov) == 1 { 16 } else { 8 };
  let kids = children(&moov, header, moov.len()).map_err(bad)?;
  let udtas: Vec<&BoxRef> = kids.iter().filter(|b| &b.kind == b"udta").collect();
  if udtas.len() > 1 {
    return Err(refused("the file has more than one moov.udta box"));
  }
  let Some(udta) = udtas.first() else {
    return Ok(Layout { ilst: None });
  };
  let Some(meta) = children(&moov, udta.body, udta.end)
    .map_err(bad)?
    .into_iter()
    .find(|b| &b.kind == b"meta")
  else {
    return Ok(Layout { ilst: None });
  };
  // The same test as the tag writer's: a "full" meta box has 4 bytes of version and flags first.
  let full = !matches!(
    moov.get(meta.body + 4..meta.body + 8),
    Some(b"hdlr" | b"ilst" | b"mhdr" | b"ctry" | b"lang")
  );
  let first = (meta.body + if full { 4 } else { 0 }).min(meta.end);
  let Some(ilst) = children(&moov, first, meta.end)
    .map_err(bad)?
    .into_iter()
    .find(|b| &b.kind == b"ilst")
  else {
    return Ok(Layout { ilst: None });
  };
  let abs = |i: usize| at + i as u64;
  let mut atoms = Vec::new();
  for b in children(&moov, ilst.body, ilst.end).map_err(bad)? {
    if matches!(&b.kind, b"free" | b"skip") {
      continue;
    }
    let index = atoms.len();
    let bytes = &moov[b.start..b.end];
    let inner = children(&moov, b.body, b.end).unwrap_or_default();
    let data: Vec<(usize, usize, usize)> = inner
      .iter()
      .filter(|k| &k.kind == b"data")
      .map(|k| (k.start, k.body, k.end))
      .collect();
    let payloads: Vec<&[u8]> = data.iter().map(|&(_, body, end)| &moov[body..end]).collect();
    let label = atom_label(b.kind, bytes, b.body - b.start);
    judge(finder, &b, bytes, &label, index, &payloads, inner.len() == data.len());
    atoms.push(AtomAt {
      size: SizeField::of(bytes, abs(b.start)),
      start: abs(b.start),
      end: abs(b.end),
      label: snapshot_label(&label),
      data: data.iter().map(|&(start, _, end)| (abs(start), abs(end))).collect(),
    });
  }
  Ok(Layout {
    ilst: Some(Ilst {
      size: SizeField::of(&moov[ilst.start..], abs(ilst.start)),
      len: (ilst.end - ilst.start) as u64,
      end: abs(ilst.end),
      atoms,
    }),
  })
}

/// The label the item snapshot gives an atom.
fn snapshot_label(label: &str) -> String {
  format!("MP4 atom {label}")
}

/// What becomes of one atom. `payloads` are the bodies of its `data` boxes, `plain` that it holds nothing
/// else.
fn judge(finder: &mut Finder, b: &BoxRef, bytes: &[u8], label: &str, index: usize, payloads: &[&[u8]], plain: bool) {
  let texts: Vec<String> = payloads.iter().map(|p| text_of(p)).collect();
  let (verdict, name) = if b.kind == FREEFORM {
    let (mean, name) = freeform_names(bytes, b.body - b.start);
    let text = |s: Option<&[u8]>| String::from_utf8_lossy(s.unwrap_or_default()).into_owned();
    (rules::mp4_freeform(&text(mean), &text(name)), text(name))
  } else {
    (rules::mp4_atom(b.kind), fourcc(b.kind))
  };
  let candidate = |kind: CleanKind| {
    Candidate::new(
      kind,
      &name,
      &texts.join(" / "),
      bytes.len() as u64,
      snapshot_label(label),
      Target::Item(index),
    )
  };
  match verdict {
    Verdict::Extra(kind) => finder.found.push(candidate(kind)),
    Verdict::Unsure => finder.kept.push(name.clone()),
    Verdict::Genre => finder.genres.push((texts.clone(), candidate(CleanKind::VideoGenre))),
    Verdict::Keep if &b.kind == b"gnre" => finder.real_genre = true,
    Verdict::Keep if &b.kind == b"covr" => {
      // Type (1 + 3 bytes) and locale, then the picture.
      if !plain || payloads.iter().any(|p| p.len() <= 8) {
        finder.unclear_picture = true;
        return;
      }
      for (part, p) in payloads.iter().enumerate() {
        let target = if part == 0 && payloads.len() == 1 {
          Target::Item(index)
        } else {
          Target::Part(index, part)
        };
        let len = p.len() as u64 + if target == Target::Item(index) { 16 } else { 8 };
        finder.pictures.push((
          false,
          Candidate::new(CleanKind::ExtraPicture, "covr", "", len, snapshot_label(label), target),
        ));
      }
    }
    Verdict::Keep => {}
  }
}

/// A `data` box's payload as text; empty when its type is not a text one.
fn text_of(payload: &[u8]) -> String {
  if payload.len() < 8 {
    return String::new();
  }
  match be24(&payload[1..4]) {
    1 => String::from_utf8_lossy(&payload[8..]).into_owned(),
    2 => {
      let units: Vec<u16> = payload[8..]
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
      String::from_utf16_lossy(&units)
    }
    _ => String::new(),
  }
}

impl Layout {
  pub(super) fn change(&self, src: &mut Source, chosen: &[Candidate]) -> Result<Change> {
    let ilst = self.ilst.as_ref().ok_or_else(|| refused("the tag is gone"))?;
    let mut edits = Edits::default();
    let (mut gone, mut changed) = (Vec::new(), Vec::new());
    let mut removed = 0u64;
    for (i, atom) in ilst.atoms.iter().enumerate() {
      let whole = chosen.iter().any(|c| c.target == Target::Item(i));
      let parts: Vec<(u64, u64)> = chosen
        .iter()
        .filter_map(|c| match c.target {
          Target::Part(a, part) if a == i => atom.data.get(part).copied(),
          _ => None,
        })
        .collect();
      if whole || (!parts.is_empty() && parts.len() == atom.data.len()) {
        edits.remove(atom.start, atom.end);
        removed += atom.end - atom.start;
        gone.push(atom.label.clone());
        continue;
      }
      if parts.is_empty() {
        continue;
      }
      let mut less = 0;
      for (start, end) in parts {
        edits.remove(start, end);
        less += end - start;
      }
      atom.size.set(&mut edits, atom.end - atom.start - less)?;
      removed += less;
      changed.push(atom.label.clone());
    }
    ilst.size.set(&mut edits, ilst.len - removed)?;
    // Every box is at least 8 bytes, so what went is always room enough for a `free` box.
    let free = u32::try_from(removed).map_err(|_| refused("the extras are too large"))?;
    let mut pad = free.to_be_bytes().to_vec();
    pad.extend_from_slice(b"free");
    pad.resize(removed as usize, 0);
    edits.insert(ilst.end, pad);
    Ok(Change {
      recipe: edits.recipe(src.len)?,
      gone,
      changed,
    })
  }
}
