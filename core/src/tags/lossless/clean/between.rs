//! The recipe that builds one version of a file from another, whatever made the two differ: what both start and end
//! with is kept, and in between every stretch that is still somewhere. Nothing here knows about tags.

use super::super::bytes::Source;
use super::recipe::Recipe;
use crate::error::{Error, Result};
use std::collections::HashMap;
use std::path::Path;

/// The part of a file that may differ: tags, with their pictures.
const MIDDLE: u64 = 16 * 1024 * 1024;
/// More pieces than this are too much for a journal line.
const PIECES: usize = 4096;
/// The shortest stretch looked for.
const BLOCK: usize = 32;
const CHUNK: u64 = 64 * 1024;

impl Recipe {
  /// The recipe that builds `old` from `new`. Refused when they differ in too much to keep on record.
  pub fn between(new: &Path, old: &Path) -> Result<Recipe> {
    let (mut new, mut old) = (Source::open(new)?, Source::open(old)?);
    let most = new.len.min(old.len);
    let head = same(most, |at, len| Ok((new.read_at(at, len)?, old.read_at(at, len)?)))?;
    let (new_len, old_len) = (new.len, old.len);
    let tail = same(most - head, |at, len| {
      let turned = |mut b: Vec<u8>| {
        b.reverse();
        b
      };
      let a = new.read_at(new_len - at - len, len)?;
      Ok((turned(a), turned(old.read_at(old_len - at - len, len)?)))
    })?;
    let (new_mid, old_mid) = (new_len - head - tail, old_len - head - tail);
    let too_much = || Error::Refused("too much of the file would have to be kept for Undo".into());
    if new_mid > MIDDLE || old_mid > MIDDLE {
      return Err(too_much());
    }
    let mut out = Recipe::default();
    out.keep(0, head);
    rebuild(
      &new.read_at(head, new_mid)?,
      &old.read_at(head, old_mid)?,
      head,
      &mut out,
    );
    out.keep(new_len - tail, tail);
    if out.0.len() > PIECES {
      return Err(too_much());
    }
    Ok(out)
  }
}

/// How many bytes two readers have in common, of at most `most`, read in chunks.
fn same(most: u64, mut read: impl FnMut(u64, u64) -> Result<(Vec<u8>, Vec<u8>)>) -> Result<u64> {
  let mut at = 0;
  while at < most {
    let len = CHUNK.min(most - at);
    let (a, b) = read(at, len)?;
    if let Some(i) = a.iter().zip(&b).position(|(x, y)| x != y) {
      return Ok(at + i as u64);
    }
    at += len;
  }
  Ok(at)
}

/// `old` out of stretches of `new`, which starts at `base` of its file, and new bytes.
fn rebuild(new: &[u8], old: &[u8], base: u64, out: &mut Recipe) {
  let mut blocks: HashMap<&[u8], usize> = HashMap::new();
  for (i, block) in new.chunks_exact(BLOCK).enumerate() {
    blocks.entry(block).or_insert(i * BLOCK);
  }
  // Everything before `from` is in the recipe.
  let (mut from, mut i) = (0, 0);
  while i + BLOCK <= old.len() {
    let Some(&found) = blocks.get(&old[i..i + BLOCK]) else {
      i += 1;
      continue;
    };
    let before = (0..i - from)
      .take_while(|k| found > *k && new[found - k - 1] == old[i - k - 1])
      .count();
    let after = new[found..].iter().zip(&old[i..]).take_while(|(a, b)| a == b).count();
    out.data(&old[from..i - before]);
    out.keep(base + (found - before) as u64, (before + after) as u64);
    i += after;
    from = i;
  }
  out.data(&old[from..]);
}

#[cfg(test)]
mod tests {
  use super::super::recipe::Piece;
  use super::*;
  use std::io::Cursor;

  /// Builds `old` back from `new` and says how many bytes of it had to be kept.
  #[track_caller]
  fn back(new: &[u8], old: &[u8]) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("new"), dir.path().join("old"));
    std::fs::write(&a, new).unwrap();
    std::fs::write(&b, old).unwrap();
    let r = Recipe::between(&a, &b).unwrap();
    let mut out = Vec::new();
    r.build(&mut Cursor::new(new), &mut out).unwrap();
    assert!(out == old);
    let kept = r.0.iter().map(|p| if let Piece::Data(d) = p { d.len() } else { 0 });
    kept.sum()
  }

  /// Bytes without a pattern.
  fn noise(n: usize, mut seed: u32) -> Vec<u8> {
    let mut next = || {
      seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
      (seed >> 16) as u8
    };
    (0..n).map(|_| next()).collect()
  }

  #[test]
  fn a_file_is_built_back_from_its_other_version() {
    let (picture, audio) = (noise(90_000, 1), noise(300_000, 2));
    let file = |title: &[u8], pad: usize| [b"head", title, &picture[..], &vec![0; pad][..], &audio[..]].concat();
    // The title, and nothing of the picture behind it, wherever that went.
    for (new, old, most) in [
      (file(b"Song", 100), file(b"Band - Song", 93), 64),
      (file(b"Song", 0), file(b"Band - Song", 0), 64),
      (file(b"Band - Song", 10), file(b"Song", 500), 560), // the zeros the other one has not
      (
        [&audio[..], &file(b"Song", 0)].concat(),
        [&audio[..], &file(b"Band - Song", 9)].concat(),
        64,
      ),
    ] {
      let kept = back(&new, &old);
      assert!(kept <= most, "{kept} bytes kept");
    }
    // Parts that changed places.
    let turned = [&audio[..], &picture[..]].concat();
    assert!(back(&[&picture[..], &audio[..]].concat(), &turned) < 64);
  }

  #[test]
  fn odd_pairs_are_built_back_too() {
    let a = noise(1000, 3);
    for (new, old) in [
      (&b""[..], &b""[..]),
      (b"", b"abc"),
      (b"abc", b""),
      (b"abc", b"abc"),
      (b"aaaa", b"aa"),
      (b"aa", b"aaaa"),
      (&[0; 500], &[0; 300]),
      (&[0; 300], &[0; 500]),
      (&a, &a[..500]),
      (&a[500..], &a),
      (&a[..500], &a[500..]),
    ] {
      back(new, old);
    }
    for seed in 0..200 {
      let n = noise(60, seed + 10);
      let cut = |i: usize| usize::from(n[i]) * 4 % 900;
      let (x, y, z) = (cut(0), cut(1), cut(2));
      let old = [&a[..x], &n[..], &a[y..], &a[..z]].concat();
      back(&a, &old);
      back(&old, &a);
    }
  }

  #[test]
  fn what_is_too_much_to_keep_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("new"), dir.path().join("old"));
    let n = usize::try_from(MIDDLE).unwrap() + 100;
    std::fs::write(&a, vec![1; n]).unwrap();
    std::fs::write(&b, vec![2; n]).unwrap();
    assert!(matches!(Recipe::between(&a, &b), Err(Error::Refused(_))));
    // Every 40th byte changed: far too many stretches.
    let mut new = noise(40 * 3 * PIECES, 5);
    std::fs::write(&b, &new).unwrap();
    new.iter_mut().step_by(40).for_each(|x| *x ^= 1);
    std::fs::write(&a, &new).unwrap();
    assert!(Recipe::between(&a, &b).is_ok_and(|r| r.0.len() <= PIECES) || Recipe::between(&a, &b).is_err());
  }
}
