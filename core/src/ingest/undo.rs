//! "Undo last change": replays a journaled batch in reverse, as a new batch whose source is
//! `undo:<batch>`, through the same mechanics as any other write. An entry whose file or playlist
//! is no longer exactly as the batch left it is refused and reported ("changed since, not
//! undone"); nothing is forced. The one exception is the title of a download ([`undo_new_title`]).

use super::back::put_back;
use super::clean::{undo_clean, Progress};
use super::companions::stem_key;
use super::cover;
use super::tagwrite::{
  commit, content_hash, delete, expect_of, give_up, playlist_state, preimage, relocate, settle_guard, side_failure,
  write_after_cover, write_playlist, write_tags, write_tags_by, Batch, Outcome, PlaylistState, CHANGED_SINCE_UNDO,
  FILE_IN_USE,
};
use super::titles::{is_title_source, DOWNLOAD_SOURCE};
use super::{
  fault, folder_label, journal, message, Applied, BatchReport, ChangeSummary, Failed, JournalEntry, Kind,
  PlaylistChange, ENRICH_SOURCE,
};
use crate::error::{Error, Result};
use crate::fs;
use crate::model::{Library, RelPath, TagSet};
use crate::playlist;
use std::collections::{HashMap, HashSet};

/// The most recent batch on THIS device that is not an undo and was not undone yet.
pub fn last_change(lib: &Library) -> Result<Option<ChangeSummary>> {
  // An undo made on another device also counts: the journal travels with the library.
  let all = journal::read_all_light(&lib.root)?;
  let (mine, others): (Vec<JournalEntry>, Vec<JournalEntry>) = all.into_iter().partition(|e| e.device == lib.device);
  let committed = || mine.iter().chain(&others).filter(|e| e.committed);
  let is_cover = |e: &JournalEntry| e.kind == Kind::PlaylistCover;
  let covers: HashSet<&str> = committed().filter(|e| is_cover(e)).map(|e| e.batch.as_str()).collect();
  // The cover that goes back before its deleted playlist does is not the undo of that delete.
  let undone: HashSet<&str> = committed()
    .filter_map(|e| Some((e, e.source.strip_prefix("undo:")?)))
    .filter(|(e, batch)| !is_cover(e) || covers.contains(batch))
    .map(|(_, batch)| batch)
    .collect();
  let mut best: Option<ChangeSummary> = None;
  for (batch, entries) in group_by_batch(&mine) {
    let first = entries[0];
    if first.source.starts_with("undo:") || first.source == "cleanup" || undone.contains(batch) {
      continue;
    }
    if let Some(s) = summarize(batch, &entries) {
      if best.as_ref().is_none_or(|b| s.ts >= b.ts) {
        best = Some(s);
      }
    }
  }
  Ok(best)
}

/// Replays a batch in reverse. Refuses (reported per entry, not applied) any entry whose current
/// file hash / playlist hash no longer matches the journaled after-state. Writes its own batch with
/// source "undo:<batch>".
///
/// Reads every device's journal, so a batch made on the PC can be undone on the phone once its
/// files have arrived. A batch that was already undone is refused as a whole. A clean-up or an enrichment
/// is a whole library in one batch, so its undo can be run again: the files an earlier run put back are
/// left out, those it did not get to (interrupted) or skipped (a file in use) are tried again. That counts
/// this device's undos only: a cleaned file keeps its size (so can one with a new year), so the phone's
/// sync does not carry it, and an undo on one device says nothing about the files of the other.
/// A batch of playlists and covers can be run again too, for what an earlier run, on any device, did not put back.
pub fn undo_batch(lib: &Library, batch: &str) -> Result<BatchReport> {
  undo_batch_with(lib, batch, &|_, _| {})
}

/// [`undo_batch`]; for a clean-up or an enrichment, `progress` gets `(files done, files in all)` before
/// each file and at the end.
pub fn undo_batch_with(lib: &Library, batch: &str, progress: Progress) -> Result<BatchReport> {
  let all = journal::read_all(&lib.root)?;
  let source = format!("undo:{batch}");
  let mut entries: Vec<&JournalEntry> = all
    .iter()
    .filter(|e| e.batch == batch && e.committed && e.kind != Kind::Cleanup)
    .collect();
  let large = !entries.is_empty() && entries.iter().all(|e| is_large(e));
  let lists = !entries.is_empty() && entries.iter().all(|e| is_playlist_kind(e.kind));
  let undone: Vec<&JournalEntry> = all
    .iter()
    .filter(|e| e.committed && e.source == source && (!large || e.device == lib.device))
    .collect();
  let undone_already = || Error::Refused("this change was undone already".into());
  if !undone.is_empty() && !lists {
    // By kind too: a clean-up can have two entries for one song, its title and its extras.
    let back: HashSet<(&RelPath, Kind)> = undone.iter().filter_map(|e| Some((undone_path(e)?, e.kind))).collect();
    entries.retain(|e| {
      !e.path_after
        .as_ref()
        .is_some_and(|p| back.contains(&(p, undone_kind(e.kind))))
    });
    if !large || entries.is_empty() {
      return Err(undone_already());
    }
  }
  let entries = cover::net(&entries);
  if entries.is_empty() {
    return Err(Error::NotFound(format!("no change {batch} to undo")));
  }
  let mut b = Batch::new(lib, &source, &[]);
  // A playlist or a cover an earlier run put back.
  let is_back = |e: &JournalEntry| {
    let like = |u: &JournalEntry| (u.kind == Kind::PlaylistCover) == (e.kind == Kind::PlaylistCover);
    lists && undone.iter().any(|u| like(u) && cover::same_list(u, e))
  };
  let todo = with_companions(&entries);
  let total = todo.len();
  // Songs whose extras were cleaned in this batch: whether they are back, and so whether the title can go back.
  let mut cleaned: HashMap<&RelPath, bool> = HashMap::new();
  for (i, (main, with_it)) in todo.into_iter().rev().enumerate() {
    if large {
      progress(i, total);
    }
    if b.stopped {
      let path = entry_path(main);
      b.not_attempted(path);
      continue;
    }
    let main_is_back = is_back(main);
    let before_it = main.path_after.as_ref().and_then(|p| cleaned.get(p)).copied();
    if main.kind == Kind::Tags && before_it == Some(false) {
      continue; // said already, with the reason
    }
    if !main_is_back {
      let mut outcome = undo_entry(&mut b, &all, main);
      let main_undone = matches!(outcome, Outcome::Done { .. });
      if let (Kind::Clean, Some(p)) = (main.kind, &main.path_after) {
        cleaned.insert(p, main_undone);
      }
      // One row per song.
      if let (Kind::Tags, Some(true), Outcome::Done { rows, .. }) = (main.kind, before_it, &mut outcome) {
        rows.clear();
      }
      b.record(outcome);
      // A track's lyrics files, and the old cover of a name a new playlist took, go back only with it, so the
      // two are never split up.
      if !main_undone {
        continue;
      }
    }
    for c in with_it.into_iter().rev().filter(|c| !is_back(c)) {
      let what = match c.kind {
        Kind::PlaylistCover => "cover not put back",
        _ => "lyrics file not put back",
      };
      match undo_entry(&mut b, &all, c) {
        // All this run had left to do.
        done @ Outcome::Done { .. } if main_is_back => drop(b.record(done)),
        Outcome::Done { .. } | Outcome::NoChange { .. } => {}
        // The new playlist had a cover of its own by then: that one stands.
        Outcome::Skipped { reason, .. } if c.kind == Kind::PlaylistCover && reason == CHANGED_SINCE_UNDO => {}
        stop @ Outcome::Stop { .. } => {
          b.record(stop);
          break;
        }
        other => b.report.failed.push(side_failure(other, what)),
      }
    }
  }
  if large {
    progress(total, total);
  }
  let r = &b.report;
  if lists && !undone.is_empty() && r.applied.is_empty() && r.skipped.is_empty() && r.failed.is_empty() {
    return Err(undone_already());
  }
  Ok(b.report)
}

/// Part of a batch that can be the whole library: a clean-up, an enrichment or the titles of downloads.
fn is_large(e: &JournalEntry) -> bool {
  e.kind == Kind::Clean || e.source == ENRICH_SOURCE || is_title_source(&e.source)
}

/// The kind of the entry that undoes one of `kind`, for those a large batch has.
pub(crate) fn undone_kind(kind: Kind) -> Kind {
  match kind {
    Kind::Lyrics => Kind::Delete,
    kind => kind,
  }
}

/// The file an undo entry is about: the one it rewrote, or the one it took away again.
pub(crate) fn undone_path(e: &JournalEntry) -> Option<&RelPath> {
  e.path_after.as_ref().or(e.path_before.as_ref())
}

/// Each entry with those that go with it in the batch: the lyrics files journaled right after their track, the cover
/// journaled right before the new playlist it made way for.
fn with_companions<'a>(entries: &[&'a JournalEntry]) -> Vec<(&'a JournalEntry, Vec<&'a JournalEntry>)> {
  let mut out: Vec<(&JournalEntry, Vec<&JournalEntry>)> = Vec::new();
  let mut ahead: Vec<&JournalEntry> = Vec::new();
  for (i, &e) in entries.iter().enumerate() {
    if entries.get(i + 1).is_some_and(|next| cover::goes_with(e, next)) {
      ahead.push(e);
      continue;
    }
    match out.last_mut() {
      Some((_, lyrics)) if is_companion(e) => lyrics.push(e),
      _ => out.push((e, std::mem::take(&mut ahead))),
    }
  }
  out
}

/// Entries grouped by batch, batches in the order they first appear.
pub(crate) fn group_by_batch(entries: &[JournalEntry]) -> Vec<(&str, Vec<&JournalEntry>)> {
  let mut at: HashMap<&str, usize> = HashMap::new();
  let mut out: Vec<(&str, Vec<&JournalEntry>)> = Vec::new();
  for e in entries {
    match at.get(e.batch.as_str()) {
      Some(&i) => out[i].1.push(e),
      None => {
        at.insert(e.batch.as_str(), out.len());
        out.push((e.batch.as_str(), vec![e]));
      }
    }
  }
  out
}

/// A batch in plain words: the first change's label, " and N more" for the rest. Lyrics files
/// that followed their track (or were added to a song the batch also changed), the old cover a new
/// playlist replaced and cleanups are not counted. `None` when nothing in it committed.
pub(crate) fn summarize(batch: &str, entries: &[&JournalEntry]) -> Option<ChangeSummary> {
  let done: Vec<&JournalEntry> = entries
    .iter()
    .copied()
    .filter(|e| e.committed && e.kind != Kind::Cleanup)
    .collect();
  let done = cover::net(&done);
  let made_way = |e: &JournalEntry| e.kind == Kind::PlaylistCover && done.iter().any(|n| cover::goes_with(e, n));
  let ts = done.iter().map(|e| e.ts).max()?;
  let songs: HashSet<String> = done
    .iter()
    .filter(|e| e.kind == Kind::Tags)
    .filter_map(|e| e.path_after.as_ref().map(stem_key))
    .collect();
  // Lyrics of a song whose tags changed too, and extras of one whose title did.
  let with_its_song = |e: &JournalEntry| {
    matches!(e.kind, Kind::Lyrics | Kind::Clean) && e.path_after.as_ref().is_some_and(|p| songs.contains(&stem_key(p)))
  };
  let shown: Vec<&JournalEntry> = done
    .iter()
    .copied()
    .filter(|e| !is_companion(e) && !with_its_song(e) && !made_way(e))
    .collect();
  let (first, count) = match shown.first() {
    Some(first) => (first.label.clone(), shown.len()),
    None => (done[0].label.clone(), done.len()),
  };
  let label = if count > 1 && shown.iter().all(|e| e.kind == Kind::PlaylistCreate) {
    format!("Made {count} playlists from folders")
  } else if count > 1 {
    format!("{first} and {} more", count - 1)
  } else {
    first
  };
  Some(ChangeSummary {
    batch: batch.to_string(),
    ts,
    label,
    count,
    other_device: false,
  })
}

/// A lyrics file that moved or went to the bin with its track (a file entry for a non-audio path).
fn is_companion(e: &JournalEntry) -> bool {
  let path = e.path_before.as_ref().or(e.path_after.as_ref());
  matches!(e.kind, Kind::Move | Kind::Rename | Kind::Delete | Kind::Ingest)
    && path.is_some_and(|p| !fs::is_audio_file(p.file_name()))
}

fn entry_path(e: &JournalEntry) -> String {
  if let Some(pc) = e.playlists_touched.first().filter(|_| is_playlist_kind(e.kind)) {
    return pc.name.clone();
  }
  e.path_after
    .as_ref()
    .or(e.path_before.as_ref())
    .map(|p| p.to_string())
    .unwrap_or_default()
}

fn is_playlist_kind(kind: Kind) -> bool {
  matches!(
    kind,
    Kind::Playlist | Kind::PlaylistCreate | Kind::PlaylistDelete | Kind::PlaylistCover
  )
}

/// The title and the artist a download's song had, written again although the file has changed since: "Enrich new
/// downloads" writes into it seconds later, and its undo gives the tags back, not the bytes. Only while the song still
/// has the title and the artist the change gave it; nothing else of it is touched.
fn undo_new_title(b: &mut Batch, e: &JournalEntry, rel: &RelPath, label: String) -> Outcome {
  let refused = || Outcome::skipped(rel.as_str(), CHANGED_SINCE_UNDO);
  let (Some(was), Some(wrote)) = (&e.tags_before, &e.tags_after) else {
    return refused();
  };
  if let Some(o) = settle_guard(b.lib, rel) {
    return o;
  }
  write_tags_by(b, rel, label, None, |now| {
    let same = |wrote: &Option<String>, now: &str| wrote.as_ref().is_none_or(|w| w.trim() == now);
    if !same(&wrote.title, &now.title) || !same(&wrote.artist, &now.artist) {
      return Err(CHANGED_SINCE_UNDO.to_string());
    }
    Ok(TagSet {
      title: was.title.clone().filter(|_| wrote.title.is_some()),
      artist: was.artist.clone().filter(|_| wrote.artist.is_some()),
      ..TagSet::default()
    })
  })
}

/// The reverse of one entry. `all`: the journals, as they were when the undo began.
fn undo_entry(b: &mut Batch, all: &[JournalEntry], e: &JournalEntry) -> Outcome {
  let not_undoable = |why: &str| Outcome::Skipped {
    path: entry_path(e),
    reason: format!("not undone: {why}"),
  };
  match e.kind {
    Kind::Tags => {
      let (Some(rel), Some(before), Some(hash)) = (&e.path_after, &e.tags_before, &e.file_hash_after) else {
        return not_undoable("no record of what the tags were");
      };
      let label = format!("Restored tags of {}", rel.file_name());
      // The bytes where they are on record, else the tags.
      match put_back(b, e, label.clone()) {
        Some(Outcome::Skipped { reason, .. }) if reason == CHANGED_SINCE_UNDO && e.source == DOWNLOAD_SOURCE => {
          undo_new_title(b, e, rel, label)
        }
        Some(outcome) => outcome,
        None => write_tags(b, rel, before, label, Some(hash)),
      }
    }
    Kind::Move | Kind::Rename => {
      let (Some(from), Some(to), Some(hash)) = (&e.path_after, &e.path_before, &e.file_hash_after) else {
        return not_undoable("no record of where the file was");
      };
      let label = if e.kind == Kind::Move {
        format!("Moved {} back to {}", from.file_name(), folder_label(to))
      } else {
        format!("Renamed {} back to {}", from.file_name(), to.file_name())
      };
      // Its lyrics files have entries of their own in this batch: no companion search here.
      relocate(b, from, to, e.kind, label, Some(hash), &e.playlists_touched, false)
    }
    Kind::Delete => restore_deleted(b, e),
    Kind::Clean => undo_clean(b, e),
    Kind::Ingest => {
      let (Some(rel), Some(hash)) = (&e.path_after, &e.file_hash_after) else {
        return not_undoable("no record of which file arrived");
      };
      let label = format!("Deleted {} (in the bin)", rel.file_name());
      delete(b, rel, label, Some(hash), &e.playlists_touched, false)
    }
    // To the bin, and only while it is byte for byte what was written.
    Kind::Lyrics => {
      let (Some(rel), Some(hash)) = (&e.path_after, &e.file_hash_after) else {
        return not_undoable("no record of which lyrics file was added");
      };
      let label = format!("Deleted {} (in the bin)", rel.file_name());
      delete(b, rel, label, Some(hash), &[], false)
    }
    Kind::Playlist | Kind::PlaylistCreate | Kind::PlaylistDelete => revert_playlist(b, all, e),
    Kind::PlaylistCover => cover::undo(b, all, e),
    Kind::Cleanup => Outcome::NoChange {
      path: entry_path(e),
      reason: "cleanups are not undone".into(),
    },
  }
}

/// Brings a deleted file back from the bin (never over a file that is there now), and puts it back
/// into the playlists it left: the exact journaled lines where a playlist is unchanged since,
/// appended at the end otherwise. Journaled as `Kind::Ingest` (a file arriving), so undoing the
/// undo bins it again.
fn restore_deleted(b: &mut Batch, e: &JournalEntry) -> Outcome {
  let lib = b.lib;
  let (Some(rel), Some(rec)) = (&e.path_before, &e.bin) else {
    return Outcome::Skipped {
      path: entry_path(e),
      reason: "not undone: no record of where the file went".into(),
    };
  };
  let path = rel.as_str();
  if lib.abs(rel).symlink_metadata().is_ok() {
    return Outcome::Skipped {
      path: path.to_string(),
      reason: CHANGED_SINCE_UNDO.into(),
    };
  }
  let mut extra_failed = Vec::new();
  let mut changes = Vec::new();
  if fs::is_audio_file(rel.file_name()) {
    for pc in &e.playlists_touched {
      match back_into(&lib.root, pc, rel) {
        Ok(Some(c)) => changes.push(c),
        Ok(None) => {}
        Err(err) => extra_failed.push(Failed {
          path: pc.name.clone(),
          error: format!("not put back into this playlist: {}", message(&err)),
        }),
      }
    }
  }
  let label = format!("Restored {} from the bin", rel.file_name());
  let mut u = b.entry(Kind::Ingest, label.clone());
  u.path_after = Some(rel.clone());
  u.bin = Some(rec.clone());
  u.playlists_touched = changes;
  if let Err(o) = preimage(lib, &u, path) {
    return o;
  }
  if let Err(err) = fs::restore_from_bin(lib, rec) {
    let reason = match err {
      Error::Exists(_) => CHANGED_SINCE_UNDO.to_string(),
      Error::NotFound(_) => "not undone: it is no longer in the bin".to_string(),
      Error::InUse(_) => FILE_IN_USE.to_string(),
      Error::Refused(m) => format!("not undone: {m}"),
      err => {
        let failed = Outcome::Failed {
          path: path.to_string(),
          err,
          counts: false,
        };
        return give_up(lib, &mut u, failed, None);
      }
    };
    let skipped = Outcome::Skipped {
      path: path.to_string(),
      reason,
    };
    return give_up(lib, &mut u, skipped, None);
  }
  fault::point("after_replace");
  let hash = fs::file_hash(&lib.abs(rel)).ok();
  if hash.is_some() && hash != e.file_hash_before {
    u.note = Some("the file brought back from the bin differs from the one deleted".into());
  }
  u.file_hash_after = hash;
  // Membership is best effort per playlist: the file is back either way.
  let mut written = Vec::new();
  for (i, mut pc) in std::mem::take(&mut u.playlists_touched).into_iter().enumerate() {
    let after = pc.after.clone().unwrap_or_default();
    let expect = expect_of(pc.before_hash.as_deref());
    match playlist::write_expecting(&lib.root, &pc.name, &after, &format!("{}-p{i}", u.id), Some(expect)) {
      Ok(()) => {
        pc.after_hash = Some(content_hash(&after));
        written.push(pc);
      }
      Err(err) => extra_failed.push(Failed {
        path: pc.name.clone(),
        error: format!("not put back into this playlist: {}", message(&err)),
      }),
    }
  }
  u.playlists_touched = written;
  if let Err(o) = commit(lib, &mut u, path) {
    return o;
  }
  Outcome::Done {
    rows: vec![Applied {
      label,
      path_before: None,
      path_after: Some(rel.to_string()),
    }],
    path_after: Some(rel.clone()),
    extra_failed,
  }
}

/// The rewrite that puts `rel` back into the playlist a delete took it out of: the journaled lines
/// when the playlist is byte-for-byte as the delete left it, else `rel` appended. `None` when the
/// playlist is gone or already lists it. A playlist another program wrote is refused, not
/// rewritten in the app's format.
fn back_into(root: &std::path::Path, pc: &PlaylistChange, rel: &RelPath) -> Result<Option<PlaylistChange>> {
  let (current, hash) = match playlist_state(root, &pc.name)? {
    PlaylistState::Present(current, hash) => (current, hash),
    PlaylistState::Foreign => return Err(playlist::foreign(&pc.name)),
    PlaylistState::Unreadable => return Err(playlist::unreadable(&pc.name)),
    PlaylistState::Absent | PlaylistState::Legacy => return Ok(None),
  };
  let after = match (&pc.before, &pc.after_hash) {
    (Some(before), Some(after_hash)) if *after_hash == hash => before.clone(),
    _ => playlist::with_added(&current.entries, std::slice::from_ref(rel)),
  };
  if after == current.entries {
    return Ok(None);
  }
  Ok(Some(PlaylistChange {
    name: pc.name.clone(),
    before: Some(current.entries),
    after: Some(after),
    before_hash: Some(hash),
    after_hash: None,
  }))
}

/// Puts a playlist back as it was before the entry: its old lines, recreated if the entry deleted
/// it, or to the bin if the entry created it. Refused unless the playlist is exactly as the entry
/// left it. A deleted one's cover goes first, so that it is never seen with another playlist's, and a
/// cut-off undo can be run again.
fn revert_playlist(b: &mut Batch, all: &[JournalEntry], e: &JournalEntry) -> Outcome {
  let Some(pc) = e.playlists_touched.first() else {
    return Outcome::NoChange {
      path: entry_path(e),
      reason: "nothing to undo".into(),
    };
  };
  let name = pc.name.as_str();
  let (current, current_hash) = match playlist_state(&b.lib.root, name) {
    Ok(PlaylistState::Present(pl, h)) => (Some(pl.entries), Some(h)),
    Ok(PlaylistState::Absent) => (None, None),
    Ok(PlaylistState::Legacy) => (None, Some(String::new())),
    Ok(PlaylistState::Foreign) => {
      return Outcome::Skipped {
        path: name.to_string(),
        reason: format!("not undone: {}", message(&playlist::foreign(name))),
      }
    }
    Ok(PlaylistState::Unreadable) => {
      return Outcome::Skipped {
        path: name.to_string(),
        reason: format!("not undone: {}", message(&playlist::unreadable(name))),
      }
    }
    Err(err) => {
      return Outcome::Failed {
        path: name.to_string(),
        err,
        counts: false,
      }
    }
  };
  if current_hash != pc.after_hash {
    return Outcome::Skipped {
      path: name.to_string(),
      reason: CHANGED_SINCE_UNDO.into(),
    };
  }
  let (kind, label) = match (&pc.before, &current) {
    (Some(_), Some(_)) => (Kind::Playlist, format!("Restored playlist {name}")),
    (Some(_), None) => (Kind::PlaylistCreate, format!("Restored playlist {name}")),
    (None, Some(_)) => (Kind::PlaylistDelete, format!("Deleted playlist {name} (in the bin)")),
    (None, None) => {
      return Outcome::NoChange {
        path: name.to_string(),
        reason: "nothing to undo".into(),
      }
    }
  };
  let change = PlaylistChange {
    name: name.to_string(),
    before: current,
    after: pc.before.clone(),
    before_hash: current_hash,
    after_hash: None,
  };
  if e.kind == Kind::PlaylistDelete && kind == Kind::PlaylistCreate {
    let cover = cover::reset_for_deleted(b, all, e);
    return write_after_cover(b, cover, "cover not put back", kind, label, change);
  }
  write_playlist(b, kind, label, change)
}
