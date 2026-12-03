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
use crate::model::{path_key, Library, RelPath};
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
/// entry, when there was one. A folder that cannot be listed is no matter: its playlists all show the mix.
pub(crate) fn reset_for_new(b: &mut Batch, name: &str) -> std::result::Result<Option<JournalEntry>, Outcome> {
  match covers::current(&b.lib.root, name) {
    Ok(Some(now)) if !now.mix => put(b, name, &NewCover::Mix, Some(now), mix_label(name)).map(Some),
    _ => Ok(None),
  }
}

/// The playlist was not written after all: its name keeps the cover it had. Best effort; the two entries together
/// changed nothing ([`net`]).
pub(crate) fn take_back(b: &mut Batch, reset: &JournalEntry) {
  // Without a journal only the very file the entry left counts as its own.
  let _ = undo(b, &[], reset);
}

/// [`noted`] for a playlist without a cover file.
const NONE: &str = "mix";

/// What a delete notes of its playlist's cover: its file's name, or [`NONE`]. Nothing when it cannot be told.
pub(crate) fn noted(lib: &Library, name: &str) -> Option<String> {
  let now = covers::current(&lib.root, name).ok()?;
  Some(now.map_or_else(|| NONE.to_string(), |f| f.name()))
}

/// The playlist the delete `e` took is about to come back: when another one of its name was made in between, the name
/// may have that one's cover now, and gets the noted one again. Any other cover that came meanwhile was chosen for
/// this playlist, on the other device, and stands. The entry, when there was one.
pub(crate) fn reset_for_deleted(
  b: &mut Batch,
  all: &[JournalEntry],
  e: &JournalEntry,
) -> std::result::Result<Option<JournalEntry>, Outcome> {
  let Some(noted) = e.cover.as_deref().filter(|_| after(all, e).any(|n| makes(n, e))) else {
    return Ok(None);
  };
  let name = name_of(e);
  let now = covers::current(&b.lib.root, name).map_err(|err| Outcome::failed(name, err))?;
  let had = CoverFile::parse(noted);
  if choice(all, rel_of(now.as_ref())) == choice(all, rel_of(had.as_ref())) {
    return Ok(None);
  }
  let back = match had.filter(|f| !f.mix).map(|f| covers::picture(&b.lib.root, &f.name())) {
    Some(Ok(bytes)) => NewCover::Picture(bytes),
    // Held by another program just now: not given up for good.
    Some(Err(Error::Io(err))) if fs::is_locked(&err) => return Err(skip_or_fail(name, err.into())),
    // One that cannot be read shows the mix.
    _ => NewCover::Mix,
  };
  put(b, name, &back, now, restored_label(name)).map(Some)
}

fn restored_label(name: &str) -> String {
  format!("Restored the cover of {name}")
}

/// Puts the cover back that was there before the entry, as a newer file. Refused unless the playlist still shows what
/// the entry left: that very file, or one an undo of every later change left in its place ([`choice`]); and unless it
/// is still that playlist, not one of its name made since.
pub(crate) fn undo(b: &mut Batch, all: &[JournalEntry], e: &JournalEntry) -> Outcome {
  let root = &b.lib.root;
  let name = name_of(e);
  let not = |why: &str| Outcome::skipped(name, &format!("not undone: {why}"));
  let left = e.path_after.as_ref().and_then(|p| CoverFile::parse(p.file_name()));
  let (Some(left), Some(hash)) = (left, &e.file_hash_after) else {
    return not("no record of which cover it was");
  };
  let now = match covers::current(root, name) {
    Ok(now) => now,
    Err(err) => return Outcome::failed(name, err),
  };
  let same_choice = choice(all, rel_of(now.as_ref())) == choice(all, e.path_after.clone());
  if !same_choice || is_another(all, e) {
    return Outcome::skipped(name, CHANGED_SINCE_UNDO);
  }
  // Its bytes are still the ones on record, too.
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
    Some(Some(f)) => match (covers::picture(root, &f.name()), &e.file_hash_before) {
      (Ok(bytes), h) if h.as_ref().is_none_or(|h| *h == hash_of(&bytes)) => NewCover::Picture(bytes),
      // It could not be read when it was replaced either: what it showed was the mix.
      (Err(_), None) => NewCover::Mix,
      (Err(_), Some(h))
        if f
          .rel()
          .and_then(|r| fs::file_hash(&b.lib.abs(&r)))
          .is_ok_and(|now| now == *h) =>
      {
        NewCover::Mix
      }
      _ => return not("the earlier picture is not there any more"),
    },
    Some(None) => return not("no record of the earlier cover"),
  };
  done(put(b, name, &back, now, restored_label(name)))
}

/// The playlist an entry is about.
fn name_of(e: &JournalEntry) -> &str {
  e.playlists_touched
    .first()
    .map(|pc| pc.name.as_str())
    .unwrap_or_default()
}

/// Both are about one playlist name, whatever its case or Unicode form.
pub(crate) fn same_list(a: &JournalEntry, b: &JournalEntry) -> bool {
  path_key(name_of(a)) == path_key(name_of(b))
}

fn rel_of(f: Option<&CoverFile>) -> Option<RelPath> {
  f.and_then(|f| f.rel().ok())
}

/// What came after `e`, as far as the journals say.
fn after<'a>(all: &'a [JournalEntry], e: &JournalEntry) -> impl Iterator<Item = &'a JournalEntry> {
  let at = all.iter().position(|o| o.id == e.id).map_or(all.len(), |at| at + 1);
  all[at..].iter().filter(|o| o.committed)
}

/// `n` made a new playlist of `e`'s name (an undo brings an old one back).
fn makes(n: &JournalEntry, e: &JournalEntry) -> bool {
  matches!(n.kind, Kind::Playlist | Kind::PlaylistCreate)
    && !n.source.starts_with("undo:")
    && n.playlists_touched.first().is_some_and(|pc| pc.before.is_none())
    && same_list(n, e)
}

/// The playlist of `e`'s name is another one now: it was deleted since, and a new one made that is not undone.
fn is_another(all: &[JournalEntry], e: &JournalEntry) -> bool {
  let mut gone = false;
  after(all, e).any(|n| {
    gone |= n.kind == Kind::PlaylistDelete && same_list(n, e);
    gone && makes(n, e) && n.batch != e.batch && !was_undone(all, n)
  })
}

/// The playlist `n` made went again with an undo.
fn was_undone(all: &[JournalEntry], n: &JournalEntry) -> bool {
  let undo = |u: &JournalEntry| u.source.strip_prefix("undo:") == Some(n.batch.as_str());
  all
    .iter()
    .any(|u| u.committed && u.kind == Kind::PlaylistDelete && undo(u) && same_list(u, n))
}

/// The cover file whose choice `file` stands for; `None`: that there was none. An undo writes what was there before
/// as a new file, and that one stands for the earlier choice. A file of a change of its own stands for itself, also
/// when it holds the same picture as an earlier one.
fn choice(all: &[JournalEntry], file: Option<RelPath>) -> Option<RelPath> {
  let mut at = file;
  // Every step goes to an older file; the count only ends what a broken journal might not.
  for _ in 0..=all.len() {
    let from = at.as_ref()?;
    let made = |e: &&JournalEntry| e.committed && is_cover(e) && e.path_after.as_ref() == Some(from);
    match all.iter().find(made).map(|by| stands_for(all, by)) {
      Some(Some(older)) => at = older,
      _ => break,
    }
  }
  at
}

/// What the file that `by` wrote stands for, when that is another file or none.
fn stands_for(all: &[JournalEntry], by: &JournalEntry) -> Option<Option<RelPath>> {
  let on_it = |e: &&JournalEntry| e.committed && same_list(e, by);
  let taken_back = |e: &&JournalEntry| e.batch == by.batch && is_cover(e) && takes_back(e, by);
  if let Some(first) = all.iter().filter(on_it).find(taken_back) {
    return Some(first.path_before.clone());
  }
  let batch = by.source.strip_prefix("undo:")?;
  let undone: Vec<&JournalEntry> = all.iter().filter(on_it).filter(|e| e.batch == batch).collect();
  let changed: Vec<&JournalEntry> = net(&undone).into_iter().filter(|e| is_cover(e)).collect();
  match (changed.as_slice(), undone.iter().find_map(|e| e.cover.as_deref())) {
    ([one], _) => Some(one.path_before.clone()),
    ([], Some(noted)) => Some(rel_of(CoverFile::parse(noted).as_ref())),
    _ => None,
  }
}

fn is_cover(e: &JournalEntry) -> bool {
  e.kind == Kind::PlaylistCover
}

/// `second` wrote again what `first` had replaced.
fn takes_back(first: &JournalEntry, second: &JournalEntry) -> bool {
  let mix = |p: &Option<RelPath>| {
    p.as_ref()
      .is_none_or(|p| CoverFile::parse(p.file_name()).is_some_and(|f| f.mix))
  };
  let same_bytes = first.file_hash_before.is_some() && first.file_hash_before == second.file_hash_after;
  first.path_after.is_some()
    && first.path_after == second.path_before
    && (same_bytes || (mix(&first.path_before) && mix(&second.path_after)))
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
  // A batch can be a whole library, read after every edit: only its covers are compared.
  let covers: Vec<&JournalEntry> = entries.iter().copied().filter(|e| is_cover(e)).collect();
  let of_a_pair = |e: &JournalEntry| is_cover(e) && covers.iter().any(|o| takes_back(e, o) || takes_back(o, e));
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
