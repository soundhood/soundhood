//! How one file is built from another: stretches kept from it and new bytes between them. A clean-up
//! is such a recipe, and so is its undo: turned round, it builds the original back from the cleaned
//! file, byte for byte, whatever the format. Nothing here knows about tags.

use super::super::bytes::Source;
use crate::error::{Error, Result};
use std::io::{Read, Seek, SeekFrom, Write};

/// One stretch of the file being built, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
  /// `len` bytes of the source file, from offset `at`.
  Keep { at: u64, len: u64 },
  /// Bytes the source file does not have.
  Data(Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recipe(pub Vec<Piece>);

impl Recipe {
  pub fn keep(&mut self, at: u64, len: u64) {
    match self.0.last_mut() {
      _ if len == 0 => {}
      Some(Piece::Keep { at: a, len: l }) if *a + *l == at => *l += len,
      _ => self.0.push(Piece::Keep { at, len }),
    }
  }

  pub fn data(&mut self, bytes: &[u8]) {
    match self.0.last_mut() {
      _ if bytes.is_empty() => {}
      Some(Piece::Data(d)) => d.extend_from_slice(bytes),
      _ => self.0.push(Piece::Data(bytes.to_vec())),
    }
  }

  /// The length of the file the recipe builds.
  pub fn built_len(&self) -> u64 {
    self
      .0
      .iter()
      .map(|p| match p {
        Piece::Keep { len, .. } => *len,
        Piece::Data(d) => d.len() as u64,
      })
      .sum()
  }

  /// The recipe that builds `src` (the file this one reads) back from the file this one builds. The
  /// bytes this recipe leaves out of `src` are read from it and become the other one's new bytes.
  pub(super) fn turned_round(&self, src: &mut Source) -> Result<Recipe> {
    let mut kept = Vec::new();
    let mut pos = 0u64;
    for p in &self.0 {
      match p {
        Piece::Keep { at, len } => {
          kept.push((*at, *len, pos));
          pos += len;
        }
        Piece::Data(d) => pos += d.len() as u64,
      }
    }
    kept.sort_unstable();
    let mut out = Recipe::default();
    let mut at = 0u64;
    for (from, len, built) in kept {
      if from < at {
        return Err(Error::Verify("a stretch of the file would be used twice".into()));
      }
      out.data(&src.read_at(at, from - at)?);
      out.keep(built, len);
      at = from + len;
    }
    if at > src.len {
      return Err(Error::Verify("the file is shorter than what was planned".into()));
    }
    out.data(&src.read_at(at, src.len - at)?);
    Ok(out)
  }

  /// Builds the file into `out` from `src`.
  pub fn build(&self, src: &mut (impl Read + Seek), out: &mut impl Write) -> Result<()> {
    for p in &self.0 {
      match p {
        Piece::Data(d) => out.write_all(d)?,
        Piece::Keep { at, len } => {
          src.seek(SeekFrom::Start(*at))?;
          let copied = std::io::copy(&mut src.by_ref().take(*len), out)?;
          if copied != *len {
            return Err(Error::Verify("the file is shorter than what was planned".into()));
          }
        }
      }
    }
    Ok(())
  }

  /// blake3 (hex) of the file the recipe builds from `src`, without writing it anywhere.
  pub fn built_hash(&self, src: &mut (impl Read + Seek)) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    self.build(src, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
  }
}

/// Changes to a file in place: each replaces a stretch by other bytes. Order does not matter.
#[derive(Debug, Default)]
pub(super) struct Edits(Vec<(u64, u64, Vec<u8>)>);

impl Edits {
  /// The bytes in `start..end` become `with`.
  pub fn replace(&mut self, start: u64, end: u64, with: Vec<u8>) {
    self.0.push((start, end, with));
  }

  pub fn remove(&mut self, start: u64, end: u64) {
    self.replace(start, end, Vec::new());
  }

  pub fn insert(&mut self, at: u64, bytes: Vec<u8>) {
    self.replace(at, at, bytes);
  }

  /// The recipe these edits make of a file of `len` bytes.
  pub fn recipe(mut self, len: u64) -> Result<Recipe> {
    self.0.sort_by_key(|(start, end, _)| (*start, *end));
    let mut out = Recipe::default();
    let mut at = 0u64;
    for (start, end, with) in &self.0 {
      if *start < at || end < start || *end > len {
        return Err(Error::Verify("two changes of the file overlap".into()));
      }
      out.keep(at, start - at);
      out.data(with);
      at = *end;
    }
    out.keep(at, len - at);
    Ok(out)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::io::Cursor;

  fn built(r: &Recipe, src: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    r.build(&mut Cursor::new(src), &mut out).unwrap();
    assert_eq!(r.built_len(), out.len() as u64);
    out
  }

  #[test]
  fn edits_build_the_changed_file_and_turn_round_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f");
    let old = b"0123456789abcdef";
    std::fs::write(&path, old).unwrap();
    let mut e = Edits::default();
    e.insert(12, b"....".to_vec());
    e.remove(2, 5);
    e.replace(8, 9, b"X".to_vec());
    e.remove(5, 6);
    let r = e.recipe(old.len() as u64).unwrap();
    let new = built(&r, old);
    assert_eq!(new, b"0167X9ab....cdef");
    let back = r.turned_round(&mut Source::open(&path).unwrap()).unwrap();
    assert_eq!(built(&back, &new), old);
    let data: usize = back
      .0
      .iter()
      .map(|p| if let Piece::Data(d) = p { d.len() } else { 0 })
      .sum();
    assert_eq!(data, 3 + 1 + 1, "only what was taken out or changed is kept");
  }

  #[test]
  fn overlapping_edits_and_a_short_source_are_errors() {
    let mut e = Edits::default();
    e.remove(2, 5);
    e.remove(4, 6);
    assert!(e.recipe(10).is_err());
    let mut e = Edits::default();
    e.remove(2, 12);
    assert!(e.recipe(10).is_err());
    let r = Recipe(vec![Piece::Keep { at: 0, len: 10 }]);
    assert!(r.build(&mut Cursor::new(b"short"), &mut Vec::new()).is_err());
  }
}
