//! The exact way back: what a change took out of a file, on record, so that Undo builds the file from before, byte for
//! byte, whatever the format. A clean-up keeps it, and a corrected title. The ready line carries the pieces ([`Removed`]);
//! more than a line should carry is in a file of its own.

use super::tagwrite::{
  check_file, give_up, not_checked_out, preimage, put_in_place, skip_or_fail, Batch, Outcome, Seen, CHANGED_SINCE_UNDO,
};
use super::{fault, journal, Applied, BackPiece, JournalEntry, Removed};
use crate::base64;
use crate::error::{Error, Result};
use crate::fs;
use crate::model::Library;
use crate::tags::clean::{Piece, Recipe};
use std::io::Write;
use std::path::PathBuf;

/// Removed bytes up to this many stay on the journal line; more go to a file of their own. The whole
/// journal is read at every start and after every edit, so it must stay small.
const INLINE_MAX: usize = 1024;

/// Puts back exactly the file `e` changed, as an entry of the same kind with the tags `e` took note of turned round.
/// Refused unless the file is still as `e` left it, and unless what it would put there is, byte for byte, the file from
/// before. `None`: there is no record to build it from.
pub(crate) fn put_back(b: &mut Batch, e: &JournalEntry, label: String) -> Option<Outcome> {
  let (Some(rel), Some(removed), Some(before), Some(after)) =
    (&e.path_after, &e.removed, &e.file_hash_before, &e.file_hash_after)
  else {
    return None;
  };
  let path = rel.as_str();
  let lib = b.lib;
  let abs = lib.abs(rel);
  if let Some(o) = check_file(&abs, path, true) {
    return Some(o);
  }
  let seen = match Seen::of(&abs) {
    Ok(s) => s,
    Err(err) => return Some(skip_or_fail(path, err)),
  };
  if seen.hash != *after {
    return Some(Outcome::skipped(path, CHANGED_SINCE_UNDO));
  }
  let recipe = unpack(lib, e, removed).ok()?;
  let mut u = b.entry(e.kind, label.clone());
  u.path_before = Some(rel.clone());
  u.path_after = Some(rel.clone());
  u.tags_before = e.tags_after.clone();
  u.tags_after = e.tags_before.clone();
  u.file_hash_before = Some(seen.hash.clone());
  if let Err(o) = preimage(lib, &u, path) {
    return Some(o);
  }
  let tmp = match fs::build_tmp(&abs, &u.id, |src, out| recipe.build(src, out)) {
    Ok(tmp) => tmp,
    Err(err) => return Some(give_up(lib, &mut u, skip_or_fail(path, err), None)),
  };
  fault::point("after_tmp_write");
  match fs::file_hash(&tmp) {
    Ok(h) if h == *before => {}
    other => {
      let _ = fs::remove_file(&tmp);
      return Some(match other {
        Ok(_) => give_up(
          lib,
          &mut u,
          not_checked_out(path),
          Some("the record does not give the original file back"),
        ),
        Err(err) => give_up(lib, &mut u, skip_or_fail(path, err), None),
      });
    }
  }
  fault::point("after_verify");
  if let Err(o) = put_in_place(lib, &mut u, &tmp, &abs, &seen, true, None) {
    return Some(o);
  }
  Some(Outcome::done(
    Applied {
      label,
      path_before: Some(rel.to_string()),
      path_after: Some(rel.to_string()),
    },
    Some(rel.clone()),
    Vec::new(),
  ))
}

/// The way back from the checked copy `tmp` to the file at `abs`, whose hash is `hash`: worked out, rehearsed (it must
/// give that file back, byte for byte), and packed for the journal entry.
pub(super) fn way_back(
  lib: &Library,
  e: &JournalEntry,
  tmp: &std::path::Path,
  abs: &std::path::Path,
  hash: &str,
) -> Result<Removed> {
  let back = Recipe::between(tmp, abs)?;
  if back.built_hash(&mut std::fs::File::open(tmp)?)? != hash {
    return Err(Error::Verify("the undo would not give the file back exactly".into()));
  }
  let (back, stored) = pack(lib, e, &back)?;
  Ok(Removed {
    items: Vec::new(),
    back,
    stored,
  })
}

/// `<root>/_Soundhood/removed/<device>/<entry id>.bin`.
fn stored_file(lib: &Library, e: &JournalEntry, name: &str) -> Result<PathBuf> {
  if name.len() != 36 || !name.ends_with(".bin") || !name[..32].bytes().all(|c| c.is_ascii_hexdigit()) {
    return Err(Error::InvalidPath("not a name the app gives".into()));
  }
  let dir = journal::device_folder(&lib.root.join(fs::APP_DIR).join("removed"), &e.device)?;
  Ok(dir.join(name))
}

/// The pieces of `back` for the journal. More removed bytes than a line should carry (a long description,
/// pictures) go to a file of their own first: written beside its name, fsynced, renamed.
pub(super) fn pack(lib: &Library, e: &JournalEntry, back: &Recipe) -> Result<(Vec<BackPiece>, Option<String>)> {
  let large = back
    .0
    .iter()
    .map(|p| if let Piece::Data(d) = p { d.len() } else { 0 })
    .sum::<usize>()
    > INLINE_MAX;
  let mut bytes = Vec::new();
  let pieces = back
    .0
    .iter()
    .map(|p| match p {
      Piece::Keep { at, len } => BackPiece::Keep(*at, *len),
      Piece::Data(d) if large => {
        let at = bytes.len() as u64;
        bytes.extend_from_slice(d);
        BackPiece::Stored(at, d.len() as u64)
      }
      Piece::Data(d) => BackPiece::Add(base64::encode(d)),
    })
    .collect();
  if !large {
    return Ok((pieces, None));
  }
  let name = format!("{}.bin", e.id);
  let path = stored_file(lib, e, &name)?;
  if let Some(dir) = path.parent() {
    std::fs::create_dir_all(dir)?;
  }
  let part = path.with_extension("part");
  let written = (|| -> Result<()> {
    let mut f = std::fs::File::create(&part)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&part, &path)?;
    if let Some(dir) = path.parent() {
      let _ = fs::fsync(dir);
    }
    Ok(())
  })();
  if let Err(err) = written {
    let _ = std::fs::remove_file(&part);
    return Err(err);
  }
  Ok((pieces, Some(name)))
}

/// Removes the stored bytes of a clean-up that did not happen.
pub(super) fn discard(lib: &Library, e: &JournalEntry, stored: Option<&str>) {
  if let Some(path) = stored.and_then(|n| stored_file(lib, e, n).ok()) {
    let _ = std::fs::remove_file(path);
  }
}

/// The recipe a journal entry keeps. What it builds is checked against the original's hash, so
/// nothing here needs to be trusted.
fn unpack(lib: &Library, e: &JournalEntry, removed: &Removed) -> Result<Recipe> {
  let stored = match &removed.stored {
    Some(name) => std::fs::read(stored_file(lib, e, name)?)?,
    None => Vec::new(),
  };
  let bad = || Error::Other("the record of what was removed cannot be read".into());
  let mut out = Recipe::default();
  for p in &removed.back {
    match p {
      BackPiece::Keep(at, len) => out.keep(*at, *len),
      BackPiece::Add(text) => out.data(&base64::decode(text).ok_or_else(bad)?),
      BackPiece::Stored(at, len) => {
        let end = at.checked_add(*len).ok_or_else(bad)?;
        let range = usize::try_from(*at)
          .ok()
          .zip(usize::try_from(end).ok())
          .ok_or_else(bad)?;
        out.data(stored.get(range.0..range.1).ok_or_else(bad)?);
      }
    }
  }
  Ok(out)
}
