//! Playlist covers, the writes: a new file in `_Playlists/_covers/` for every change, never a changed or removed one
//! (why: `playlist::covers`). The mechanics are those of a new lyrics file: the hash of what is to be written goes on
//! the pre-image, then a hidden temp, fsynced and hashed, then a rename that never replaces, then the commit line.
//!
//! An undo adds one more file with what was there before, because a file taken away would come back from the other
//! device with the next sync. The files a newer one replaces stay.

use super::tagwrite::{
  changed_since, commit, give_up, now_ms, preimage, skip_or_fail, Batch, Outcome, CHANGED_SINCE_UNDO, NOT_CHECKED_OUT,
};
use super::{fault, Applied, JournalEntry, Kind, NewCover, PlaylistChange};
use crate::error::{Error, Result};
use crate::fs;
use crate::playlist::covers::{self, CoverFile};

/// The cover the user chose for a playlist that is there.
pub(crate) fn set(b: &mut Batch, name: &str, cover: &NewCover) -> Outcome {
  let root = &b.lib.root;
  let on_disk = match covers::playlist_on_disk(root, name) {
    Ok(Some(found)) => found,
    Ok(None) => return Outcome::failed(name, Error::NotFound(format!("No playlist named {name}"))),
    Err(e) => return Outcome::failed(name, e),
  };
  let name = on_disk.as_str();
  let now = match covers::current(root, name) {
    Ok(now) => now,
    Err(e) => return Outcome::failed(name, e),
  };
  let label = match cover {
    NewCover::Mix if now.as_ref().is_none_or(|f| f.mix) => {
      return Outcome::no_change(name, "already the default mix");
    }
    NewCover::Mix => mix_label(name),
    NewCover::Picture(bytes) => {
      if let Err(e) = covers::check(bytes) {
        return Outcome::failed(name, e);
      }
      let same = |f: &CoverFile| covers::picture(root, &f.name()).is_ok_and(|b| b == *bytes);
      if now.as_ref().is_some_and(same) {
        return Outcome::no_change(name, "already its cover");
      }
      format!("Changed the cover of {name}")
    }
  };
  done(put(b, name, cover, now, label))
}

fn mix_label(name: &str) -> String {
  format!("Set the cover of {name} to the default mix")
}

/// The report row of a cover. It names no file: the lists of songs have nothing to read again.
fn done(put: std::result::Result<JournalEntry, Outcome>) -> Outcome {
  match put {
    Ok(e) => Outcome::done(
      Applied {
        label: e.label,
        path_before: None,
        path_after: None,
      },
      None,
      Vec::new(),
    ),
    Err(outcome) => outcome,
  }
}

/// A playlist `name` is about to be made: the picture an earlier one of its name left is replaced by the mix. The
/// entry, when there was one.
pub(crate) fn reset_for_new(b: &mut Batch, name: &str) -> std::result::Result<Option<JournalEntry>, Outcome> {
  match covers::current(&b.lib.root, name) {
    Ok(Some(now)) if !now.mix => put(b, name, &NewCover::Mix, Some(now), mix_label(name)).map(Some),
    Ok(_) => Ok(None),
    Err(e) => Err(Outcome::failed(name, e)),
  }
}

/// The playlist was not made after all: its name keeps the picture it had. Best effort; the two entries together
/// changed nothing ([`net`]).
pub(crate) fn take_back(b: &mut Batch, reset: &JournalEntry) {
  let _ = undo(b, reset);
}

/// Puts the cover back that was there before the entry, as a newer file. Refused unless the playlist shows what the
/// entry left: the same picture, whichever file holds it now (the undo of a later change writes it again), or the mix.
pub(crate) fn undo(b: &mut Batch, e: &JournalEntry) -> Outcome {
  let root = &b.lib.root;
  let name = e
    .playlists_touched
    .first()
    .map(|pc| pc.name.as_str())
    .unwrap_or_default();
  let not = |why: &str| Outcome::skipped(name, &format!("not undone: {why}"));
  let left = e.path_after.as_ref().and_then(|p| CoverFile::parse(p.file_name()));
  let (Some(left), Some(hash)) = (left, &e.file_hash_after) else {
    return not("no record of which cover it was");
  };
  let now = match covers::current(root, name) {
    Ok(now) => now,
    Err(err) => return Outcome::failed(name, err),
  };
  let as_left = match &now {
    Some(f) if !f.mix && !left.mix => f.rel().and_then(|r| fs::file_hash(&b.lib.abs(&r))).map(|h| h == *hash),
    f => Ok(left.mix && f.as_ref().is_none_or(|f| f.mix)),
  };
  match as_left {
    Ok(true) => {}
    Ok(false) => return Outcome::skipped(name, CHANGED_SINCE_UNDO),
    Err(err) => return skip_or_fail(name, err),
  }
  let before = e.path_before.as_ref().map(|p| CoverFile::parse(p.file_name()));
  let back = match before {
    None => NewCover::Mix,
    Some(Some(f)) if f.mix => NewCover::Mix,
    Some(Some(f)) => match covers::picture(root, &f.name()) {
      Ok(bytes) if e.file_hash_before.as_ref().is_none_or(|h| *h == hash_of(&bytes)) => NewCover::Picture(bytes),
      _ => return not("the earlier picture is not there any more"),
    },
    Some(None) => return not("no record of the earlier cover"),
  };
  let label = format!("Restored the cover of {name}");
  done(put(b, name, &back, now, label))
}

/// `reset` made way for the playlist `made` creates (in the same batch, right after it): an undo takes both back, the
/// playlist first.
pub(crate) fn goes_with(reset: &JournalEntry, made: &JournalEntry) -> bool {
  let (Some(a), Some(b)) = (reset.playlists_touched.first(), made.playlists_touched.first()) else {
    return false;
  };
  reset.kind == Kind::PlaylistCover
    && matches!(made.kind, Kind::Playlist | Kind::PlaylistCreate)
    && b.before.is_none()
    && a.name == b.name
}

/// A batch without the covers it changed and took back itself ([`take_back`]).
pub(crate) fn net<'a>(entries: &[&'a JournalEntry]) -> Vec<&'a JournalEntry> {
  let pair = |a: &JournalEntry, b: &JournalEntry| {
    a.path_after.is_some()
      && a.path_after == b.path_before
      && a.file_hash_before.is_some()
      && a.file_hash_before == b.file_hash_after
  };
  // A batch can be a whole library, read after every edit: only its covers are compared.
  let is_cover = |e: &JournalEntry| e.kind == Kind::PlaylistCover;
  let covers: Vec<&JournalEntry> = entries.iter().copied().filter(|e| is_cover(e)).collect();
  let of_a_pair = |e: &JournalEntry| is_cover(e) && covers.iter().any(|o| pair(e, o) || pair(o, e));
  entries.iter().copied().filter(|e| !of_a_pair(e)).collect()
}

fn hash_of(bytes: &[u8]) -> String {
  blake3::hash(bytes).to_hex().to_string()
}

/// The name of the next cover file: newer than `before` whatever this device's clock says.
fn next(name: &str, before: Option<&CoverFile>, mix: bool) -> Result<CoverFile> {
  let clock = u64::try_from(now_ms()).unwrap_or(0);
  let time = before.map_or(clock, |f| clock.max(f.time.saturating_add(1)));
  if time > covers::LAST_TIME {
    return Err(Error::Refused("the date of its newest cover is too far ahead".into()));
  }
  Ok(CoverFile {
    key: covers::key(name),
    time,
    id: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
    mix,
  })
}

/// Writes `cover` as the newest file of the playlist `name`, over `before`, the newest now. The committed entry.
fn put(
  b: &mut Batch,
  name: &str,
  cover: &NewCover,
  before: Option<CoverFile>,
  label: String,
) -> std::result::Result<JournalEntry, Outcome> {
  let lib = b.lib;
  let undoing = b.undoing();
  let failed = |err: Error| Outcome::failed(name, err);
  let mix = format!("{name}\n");
  let bytes = match cover {
    NewCover::Picture(bytes) => bytes.as_slice(),
    NewCover::Mix => mix.as_bytes(),
  };
  let file = next(name, before.as_ref(), *cover == NewCover::Mix).map_err(failed)?;
  let to = file.rel().map_err(failed)?;
  let dest = lib.abs(&to);
  let hash = hash_of(bytes);

  let mut e = b.entry(Kind::PlaylistCover, label);
  if let Some(f) = &before {
    let from = f.rel().map_err(failed)?;
    e.file_hash_before = fs::file_hash(&lib.abs(&from)).ok();
    e.path_before = Some(from);
  }
  e.path_after = Some(to);
  e.file_hash_after = Some(hash.clone());
  // Whose cover it is; its lines are not touched.
  e.playlists_touched = vec![PlaylistChange {
    name: name.to_string(),
    before: None,
    after: None,
    before_hash: None,
    after_hash: None,
  }];
  preimage(lib, &e, name)?;
  let dir = covers::dir(&lib.root);
  if let Err(err) = std::fs::create_dir_all(&dir) {
    return Err(give_up(lib, &mut e, failed(err.into()), None));
  }
  // Before the picture, so that the gallery never sees it.
  covers::keep_out_of_gallery(lib);
  let ext = if file.mix { "mix" } else { "jpg" };
  let tmp = match fs::new_tmp(&dir, &e.id, ext, bytes) {
    Ok(tmp) => tmp,
    Err(err) => return Err(give_up(lib, &mut e, skip_or_fail(name, err), None)),
  };
  // From here every way out but success removes the temp.
  fault::point("after_tmp_write");
  let placed = (|| {
    if fs::file_hash(&tmp).ok().as_deref() != Some(hash.as_str()) {
      return Err(failed(Error::Verify(NOT_CHECKED_OUT.into())));
    }
    fault::point("after_verify");
    fault::hook("before_replace", &dir);
    // A cover the other device chose may have arrived meanwhile: it is not put in the shade unseen.
    match covers::current(&lib.root, name) {
      Ok(now) if now == before => {}
      Ok(_) => return Err(Outcome::skipped(name, changed_since(undoing))),
      Err(err) => return Err(skip_or_fail(name, err)),
    }
    fs::place_new(&tmp, &dest).map_err(|err| match err {
      Error::Exists(_) => Outcome::skipped(name, changed_since(undoing)),
      err => skip_or_fail(name, err),
    })
  })();
  if let Err(outcome) = placed {
    let _ = fs::remove_file(&tmp);
    return Err(give_up(lib, &mut e, outcome, None));
  }
  fault::point("after_replace");
  commit(lib, &mut e, name)?;
  Ok(e)
}
