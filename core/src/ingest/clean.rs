//! "Clean up song files": the extras a download left in the files are counted ([`scan_extras`]), then
//! taken out through the one write path ([`clean_library`]), the whole run as one batch.
//!
//! Each file is its own journaled change, like a tag edit: pre-image -> hidden copy built by the plan's
//! recipe -> the undo rehearsed on the copy (it must give the original back, byte for byte) -> the
//! copy checked item by item, read back and decoded -> ready line -> last look -> rename -> commit
//! line. The ready line carries what was taken out and the pieces that build the original back
//! ([`Removed`]; more than a line should carry is in a file of its own), so Undo needs nothing else, also
//! after a restart or on the other device. It is refused when the file is no longer exactly as the
//! clean-up left it.

use super::tagwrite::{
  audio_guard, check_file, give_up, preimage, put_in_place, settle_guard, skip_or_fail, Batch, OpResult, Outcome, Seen,
  CHANGED_SINCE_UNDO, NOT_CHECKED_OUT, UNREADABLE_TAGS,
};
use super::undo::{group_by_batch, summarize, undone_path};
use super::{
  decode, fault, journal, message, Applied, BackPiece, BatchReport, ChangeSummary, JournalEntry, Kind, Removed,
};
use crate::base64;
use crate::error::{Error, Result};
use crate::fs;
use crate::model::{Library, RelPath};
use crate::tags::clean::{self, Piece, Recipe};
use crate::tags::{self, Analysis, CleanKind};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

/// Removed bytes up to this many stay on the journal line; more go to a file of their own. The whole
/// journal is read at every start and after every edit, so it must stay small.
const INLINE_MAX: usize = 1024;
/// Examples kept per kind. Of keyword lists every one is kept: the user sees the text of each before it goes.
const EXAMPLES: usize = 3;

/// A cloud file whose bytes are elsewhere: reading it would make the sync client download it.
pub(crate) const ONLINE_ONLY: &str = "online only, not on this device";
/// See [`clean::check`]: the file itself reads another way without the items.
const READS_DIFFERENTLY: &str = "its other tags would read differently afterwards, so nothing was changed";

/// `(files done, files in all)`.
pub type Progress<'a> = &'a (dyn Fn(usize, usize) + Sync);
/// True once the user asked to stop.
pub type Stop<'a> = &'a (dyn Fn() -> bool + Sync);

/// One extra found by the scan, as an example of its kind.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CleanExample {
  pub path: String,
  /// The item's own name ("©cmt", "TXXX:purl").
  pub name: String,
  /// What it says, cut short; empty when it is not text. Of a keyword list the whole of it, all the file's genre
  /// values with "; " between them.
  pub text: String,
}

/// How much of one kind the library holds.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KindCount {
  pub kind: CleanKind,
  pub files: usize,
  pub bytes: u64,
  pub examples: Vec<CleanExample>,
}

/// How many files hold exactly these kinds (what a choice of kinds would change is counted from it).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KindsCount {
  pub kinds: Vec<CleanKind>,
  pub files: usize,
}

/// A reason or an item's name, and how many files it stands for.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct NamedCount {
  pub name: String,
  pub files: usize,
  /// One of them.
  pub path: String,
}

/// What [`scan_extras`] found. Nothing was written.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct CleanScan {
  /// Files looked at.
  pub total: usize,
  pub kinds: Vec<KindCount>,
  pub combinations: Vec<KindsCount>,
  /// Files that could not be checked, or cannot be cleaned, by reason.
  pub left: Vec<NamedCount>,
  /// Items no rule knows, by name: they are kept.
  pub kept: Vec<NamedCount>,
  /// The scan was stopped; the counts are not the library's.
  pub stopped: bool,
}

/// Looks through every audio file's tag for extras. Reads only; several files at once.
pub fn scan_extras(lib: &Library, progress: Progress, stop: Stop) -> Result<CleanScan> {
  let files = fs::scan(&lib.root)?;
  let done = AtomicUsize::new(0);
  progress(0, files.len());
  let found: Vec<Option<(RelPath, Result<Analysis>)>> = files
    .par_iter()
    .map(|f| {
      if stop() {
        return None;
      }
      let abs = lib.abs(&f.rel);
      let a = match online_only(&abs) {
        true => Err(Error::Refused(ONLINE_ONLY.into())),
        false => tags::extras(&abs),
      };
      progress(done.fetch_add(1, Ordering::Relaxed) + 1, files.len());
      Some((f.rel.clone(), a))
    })
    .collect();
  let mut out = CleanScan {
    total: done.load(Ordering::Relaxed),
    stopped: found.iter().any(Option::is_none),
    ..CleanScan::default()
  };
  let mut kinds: BTreeMap<CleanKind, KindCount> = BTreeMap::new();
  let mut combinations: BTreeMap<Vec<CleanKind>, usize> = BTreeMap::new();
  let mut left: BTreeMap<String, (usize, String)> = BTreeMap::new();
  let mut kept: BTreeMap<String, (usize, String)> = BTreeMap::new();
  let tally = |map: &mut BTreeMap<String, (usize, String)>, name: String, rel: &RelPath| {
    map.entry(name).or_insert_with(|| (0, rel.to_string())).0 += 1;
  };
  for (rel, a) in found.into_iter().flatten() {
    let a = match a {
      Ok(a) => a,
      // Gone since the folder was listed.
      Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => continue,
      Err(e) => {
        tally(&mut left, left_reason(&e, &rel), &rel);
        continue;
      }
    };
    let mut names: Vec<String> = a.kept;
    names.sort();
    names.dedup();
    for name in names {
      tally(&mut kept, name, &rel);
    }
    let mut own: Vec<CleanKind> = Vec::new();
    for x in a.extras {
      let k = kinds.entry(x.kind).or_insert_with(|| KindCount {
        kind: x.kind,
        files: 0,
        bytes: 0,
        examples: Vec::new(),
      });
      k.bytes += x.bytes;
      let keywords = x.kind == CleanKind::KeywordGenre;
      if !own.contains(&x.kind) {
        own.push(x.kind);
        k.files += 1;
        if keywords || k.examples.len() < EXAMPLES {
          k.examples.push(CleanExample {
            path: rel.to_string(),
            name: x.name,
            text: x.text,
          });
        }
      } else if let Some(mine) = k.examples.last_mut().filter(|_| keywords) {
        mine.text = format!("{}; {}", mine.text, x.text);
      }
    }
    if !own.is_empty() {
      own.sort();
      *combinations.entry(own).or_default() += 1;
    }
  }
  let named = |map: BTreeMap<String, (usize, String)>| -> Vec<NamedCount> {
    let mut v: Vec<NamedCount> = map
      .into_iter()
      .map(|(name, (files, path))| NamedCount { name, files, path })
      .collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.files));
    v
  };
  out.kinds = kinds.into_values().collect();
  out.combinations = combinations
    .into_iter()
    .map(|(kinds, files)| KindsCount { kinds, files })
    .collect();
  out.left = named(left);
  out.kept = named(kept);
  Ok(out)
}

pub(crate) fn online_only(abs: &Path) -> bool {
  matches!(fs::stamp_if_local(abs), Ok(None))
}

/// Why the scan leaves a file alone, in the words the run would use.
fn left_reason(e: &Error, rel: &RelPath) -> String {
  match look_refusal(rel.as_str(), e) {
    Outcome::Skipped { reason, .. } => reason,
    _ => UNREADABLE_TAGS.to_string(),
  }
}

/// What [`clean_library`] is asked to do.
#[derive(Clone, Debug, Default)]
pub struct CleanOptions {
  pub kinds: Vec<CleanKind>,
  /// The track playing now: skipped with "playing now".
  pub protected: Vec<RelPath>,
  /// Only these files; `None` = the whole library.
  pub only: Option<Vec<RelPath>>,
  /// Continue this clean-up's batch (the playing song, once the player let go of it), so one Undo
  /// takes it all back. Ignored unless it is a clean-up of this device.
  pub batch: Option<String>,
}

/// One cleaned file and what was taken out of it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CleanedFile {
  pub path: String,
  pub kinds: Vec<CleanKind>,
}

/// What a run did. Files with nothing to remove are only counted.
#[derive(Serialize, Clone, Debug, Default)]
pub struct CleanReport {
  #[serde(flatten)]
  pub report: BatchReport,
  pub cleaned: Vec<CleanedFile>,
  /// Bytes of tag items taken out (the files keep their size).
  pub bytes: u64,
  /// Files looked at that had nothing to remove.
  pub nothing: usize,
  /// Files in all.
  pub total: usize,
  /// The user stopped it: the files not reached are as they were, and running it again goes on.
  pub stopped: bool,
}

/// Takes the extras of the chosen kinds out of every file that has any, one file at a time, as one
/// batch. `stop` is asked before each file; a file is never left half done. A file that has nothing
/// to remove is not opened for writing and not journaled, so running it again only does the rest.
pub fn clean_library(lib: &Library, opts: &CleanOptions, progress: Progress, stop: Stop) -> Result<CleanReport> {
  let files: Vec<RelPath> = match &opts.only {
    Some(only) => only.clone(),
    None => fs::scan(&lib.root)?.into_iter().map(|f| f.rel).collect(),
  };
  let mut b = Batch::new(lib, "user", &opts.protected);
  if let Some(id) = opts
    .batch
    .as_deref()
    .filter(|id| continues(lib, id, |e| e.kind == Kind::Clean))
  {
    b.id = id.to_string();
    b.report.batch = id.to_string();
  }
  let mut out = CleanReport {
    total: files.len(),
    ..CleanReport::default()
  };
  let mut seen = HashSet::new();
  for (i, rel) in files.iter().enumerate() {
    progress(i, files.len());
    if stop() {
      out.stopped = true;
      break;
    }
    // By the exact path: two files whose names differ only in Unicode form are two files.
    if !seen.insert(rel.as_str()) {
      continue;
    }
    let mut taken = Taken::default();
    let outcome = clean_file(&mut b, rel, &opts.kinds, &mut taken);
    if matches!(outcome, Outcome::NoChange { .. }) {
      out.nothing += 1;
      b.nothing_to_do();
      continue;
    }
    if let OpResult::Done(_) = b.record(outcome) {
      out.bytes += taken.bytes;
      out.cleaned.push(CleanedFile {
        path: rel.to_string(),
        kinds: taken.kinds,
      });
    }
    if b.stopped {
      break;
    }
  }
  if !out.stopped && !b.stopped {
    progress(files.len(), files.len());
  }
  out.report = b.report;
  Ok(out)
}

/// `batch` is one this device made of `mine` and nothing else, and it was not undone.
pub(crate) fn continues(lib: &Library, batch: &str, mine: impl Fn(&JournalEntry) -> bool) -> bool {
  let Ok(entries) = journal::read_device(&lib.root, &lib.device) else {
    return false;
  };
  let own: Vec<&JournalEntry> = entries.iter().filter(|e| e.batch == batch).collect();
  let undo = format!("undo:{batch}");
  !own.is_empty()
    && own.iter().all(|e| mine(e) && !e.source.starts_with("undo:"))
    && !entries.iter().any(|e| e.committed && e.source == undo)
}

/// What one file lost.
#[derive(Default)]
struct Taken {
  kinds: Vec<CleanKind>,
  bytes: u64,
}

/// A file the clean-up leaves alone because its tag cannot be read or changed this exactly: a skip
/// with the plain reason, never a failure, and nothing is journaled.
fn look_refusal(path: &str, e: &Error) -> Outcome {
  match e {
    Error::Refused(m) => Outcome::skipped(path, m.split_once('\n').map_or(m.as_str(), |(plain, _)| plain)),
    Error::Io(io) if fs::is_locked(io) => skip_or_fail(path, Error::InUse(path.to_string())),
    Error::Io(io) => skip_or_fail(path, Error::Other(super::plain_io(io))),
    _ => Outcome::skipped(path, UNREADABLE_TAGS),
  }
}

/// Tier 1 clean-up of one file.
fn clean_file(b: &mut Batch, rel: &RelPath, kinds: &[CleanKind], taken: &mut Taken) -> Outcome {
  let path = rel.as_str();
  let lib = b.lib;
  let abs = lib.abs(rel);
  if online_only(&abs) {
    return Outcome::skipped(path, ONLINE_ONLY);
  }
  // Reading the tag comes first: most files have nothing to remove, and those are only looked at.
  match tags::extras(&abs) {
    Ok(a) if !a.extras.iter().any(|x| kinds.contains(&x.kind)) => {
      return Outcome::no_change(path, "nothing to remove");
    }
    Ok(_) => {}
    Err(e) => return look_refusal(path, &e),
  }
  if let Some(o) = audio_guard(b, rel)
    .or_else(|| settle_guard(lib, rel))
    .or_else(|| check_file(&abs, path, false))
  {
    return o;
  }
  let seen = match Seen::of(&abs) {
    Ok(s) => s,
    Err(e) => return skip_or_fail(path, e),
  };
  let plan = match clean::plan(&abs, kinds) {
    Ok(Some(p)) => p,
    Ok(None) => return Outcome::no_change(path, "nothing to remove"),
    Err(e) => return look_refusal(path, &e),
  };
  let before = match tags::read(&abs) {
    Ok(t) => t,
    Err(Error::Tag(_)) => return Outcome::skipped(path, UNREADABLE_TAGS),
    Err(e) => return skip_or_fail(path, e),
  };
  let label = format!("Cleaned {}", rel.file_name());
  let mut e = b.entry(Kind::Clean, label.clone());
  e.path_before = Some(rel.clone());
  e.path_after = Some(rel.clone());
  e.file_hash_before = Some(seen.hash.clone());
  if let Err(o) = preimage(lib, &e, path) {
    return o;
  }
  let tmp = match fs::build_tmp(&abs, &e.id, |src, out| plan.recipe.build(src, out)) {
    Ok(tmp) => tmp,
    Err(err) => return give_up(lib, &mut e, skip_or_fail(path, err), None),
  };
  fault::hook("after_tmp", &abs);
  // From here every way out removes the temp; the original is untouched until the rename.
  let checked = (|| -> Result<Checked> {
    fault::point("after_tmp_write");
    if plan.back.built_hash(&mut std::fs::File::open(&tmp)?)? != seen.hash {
      return Err(Error::Verify("the undo would not give the file back exactly".into()));
    }
    if let Some(why) = clean::check(&tmp, &plan, &before)? {
      return Ok(Checked::ReadsDifferently(why));
    }
    let note = decode::check(&tmp, &abs, before.duration_ms)?;
    fault::point("after_verify");
    fs::fsync(&tmp)?;
    Ok(Checked::Right(note))
  })();
  let note = match checked {
    Ok(Checked::Right(note)) => note,
    // Nothing went wrong, and no other run will do better: a skip, so it never adds up to a stop.
    Ok(Checked::ReadsDifferently(why)) => {
      let _ = fs::remove_file(&tmp);
      return give_up(lib, &mut e, Outcome::skipped(path, READS_DIFFERENTLY), Some(&why));
    }
    Err(err) => {
      let _ = fs::remove_file(&tmp);
      return give_up(lib, &mut e, not_checked_out(path), Some(&message(&err)));
    }
  };
  match pack(lib, &e, &plan.back) {
    Ok((back, stored)) => {
      e.removed = Some(Removed {
        items: plan.extras.clone(),
        back,
        stored,
      });
    }
    Err(err) => {
      let _ = fs::remove_file(&tmp);
      return give_up(lib, &mut e, skip_or_fail(path, err), None);
    }
  }
  let stored = e.removed.as_ref().and_then(|r| r.stored.clone());
  if let Err(o) = put_in_place(lib, &mut e, &tmp, &abs, &seen, false, note) {
    if !matches!(o, Outcome::Stop { .. }) {
      discard(lib, &e, stored.as_deref());
    }
    return o;
  }
  for x in &plan.extras {
    if !taken.kinds.contains(&x.kind) {
      taken.kinds.push(x.kind);
    }
    taken.bytes += x.bytes;
  }
  taken.kinds.sort();
  Outcome::done(
    Applied {
      label,
      path_before: Some(rel.to_string()),
      path_after: Some(rel.to_string()),
    },
    Some(rel.clone()),
    Vec::new(),
  )
}

/// What the checks of a cleaned copy came to.
enum Checked {
  /// It may replace the file; what the journal should note.
  Right(Option<String>),
  /// See [`clean::check`].
  ReadsDifferently(String),
}

fn not_checked_out(path: &str) -> Outcome {
  Outcome::Failed {
    path: path.to_string(),
    err: Error::Verify(NOT_CHECKED_OUT.into()),
    counts: true,
  }
}

/// Puts back exactly the file a clean-up changed. Refused unless the file is still as the clean-up
/// left it, and unless what it would put there is, byte for byte, the file from before.
pub(crate) fn undo_clean(b: &mut Batch, e: &JournalEntry) -> Outcome {
  let (Some(rel), Some(removed), Some(before), Some(after)) =
    (&e.path_after, &e.removed, &e.file_hash_before, &e.file_hash_after)
  else {
    let path = e.path_after.as_ref().map(|p| p.to_string()).unwrap_or_default();
    return Outcome::skipped(&path, "not undone: no record of what was removed");
  };
  let path = rel.as_str();
  let lib = b.lib;
  let abs = lib.abs(rel);
  if let Some(o) = check_file(&abs, path, true) {
    return o;
  }
  let seen = match Seen::of(&abs) {
    Ok(s) => s,
    Err(err) => return skip_or_fail(path, err),
  };
  if seen.hash != *after {
    return Outcome::skipped(path, CHANGED_SINCE_UNDO);
  }
  let recipe = match unpack(lib, e, removed) {
    Ok(r) => r,
    Err(_) => return Outcome::skipped(path, "not undone: what was removed is no longer on record"),
  };
  let label = format!("Put back what was cleaned from {}", rel.file_name());
  let mut u = b.entry(Kind::Clean, label.clone());
  u.path_before = Some(rel.clone());
  u.path_after = Some(rel.clone());
  u.file_hash_before = Some(seen.hash.clone());
  if let Err(o) = preimage(lib, &u, path) {
    return o;
  }
  let tmp = match fs::build_tmp(&abs, &u.id, |src, out| recipe.build(src, out)) {
    Ok(tmp) => tmp,
    Err(err) => return give_up(lib, &mut u, skip_or_fail(path, err), None),
  };
  fault::point("after_tmp_write");
  match fs::file_hash(&tmp) {
    Ok(h) if h == *before => {}
    other => {
      let _ = fs::remove_file(&tmp);
      return match other {
        Ok(_) => give_up(
          lib,
          &mut u,
          not_checked_out(path),
          Some("the record does not give the original file back"),
        ),
        Err(err) => give_up(lib, &mut u, skip_or_fail(path, err), None),
      };
    }
  }
  fault::point("after_verify");
  if let Err(o) = put_in_place(lib, &mut u, &tmp, &abs, &seen, true, None) {
    return o;
  }
  Outcome::done(
    Applied {
      label,
      path_before: Some(rel.to_string()),
      path_after: Some(rel.to_string()),
    },
    Some(rel.clone()),
    Vec::new(),
  )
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
fn pack(lib: &Library, e: &JournalEntry, back: &Recipe) -> Result<(Vec<BackPiece>, Option<String>)> {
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
fn discard(lib: &Library, e: &JournalEntry, stored: Option<&str>) {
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

/// The newest clean-up with files that can still be put back, whatever other changes came after it:
/// `count` is how many. This device's own come first; without one, those another device made (or this
/// one before it was installed again), as long as their files are here as it left them. A file put back
/// already, gone, or changed after the clean-up is not counted (by its time alone: the undo itself
/// compares the bytes).
pub fn last_clean(lib: &Library) -> Result<Option<ChangeSummary>> {
  let all = journal::read_all_light(&lib.root)?;
  let mut own: Option<ChangeSummary> = None;
  let mut others: Vec<(ChangeSummary, Vec<&JournalEntry>)> = Vec::new();
  for (mut s, left) in still_undoable(lib, &all, |e| e.kind == Kind::Clean) {
    if left[0].device == lib.device {
      if own.as_ref().is_none_or(|b| s.ts >= b.ts) {
        own = Some(s);
      }
    } else {
      s.other_device = true;
      others.push((s, left));
    }
  }
  if own.is_some() {
    return Ok(own);
  }
  others.sort_by_key(|(s, _)| std::cmp::Reverse(s.ts));
  let held = others.into_iter().find(|(_, left)| cleaned_here(lib, left));
  Ok(held.map(|(s, _)| s))
}

/// The batches of `mine` with files an undo could still put back, each with the entries of those: not put
/// back already by an undo on this device, and as the batch left them ([`as_left`]).
pub(crate) fn still_undoable<'a>(
  lib: &Library,
  all: &'a [JournalEntry],
  mine: impl Fn(&JournalEntry) -> bool,
) -> Vec<(ChangeSummary, Vec<&'a JournalEntry>)> {
  let mut newest: HashMap<&RelPath, &JournalEntry> = HashMap::new();
  let mut back: HashMap<&str, HashSet<&RelPath>> = HashMap::new();
  for e in all.iter().filter(|e| e.committed) {
    if let Some(rel) = &e.path_after {
      newest.insert(rel, e);
    }
    if e.device == lib.device {
      if let (Some(batch), Some(rel)) = (e.source.strip_prefix("undo:"), undone_path(e)) {
        back.entry(batch).or_default().insert(rel);
      }
    }
  }
  let mut out = Vec::new();
  for (batch, entries) in group_by_batch(all) {
    let done = back.get(batch);
    let left: Vec<&JournalEntry> = entries
      .into_iter()
      .filter(|e| mine(e) && e.committed && !e.source.starts_with("undo:"))
      .filter(|e| {
        let rel = e.path_after.as_ref();
        rel.is_some_and(|r| !done.is_some_and(|d| d.contains(r)))
      })
      .filter(|e| as_left(lib, e, &newest))
      .collect();
    if let Some(s) = summarize(batch, &left) {
      out.push((s, left));
    }
  }
  out
}

/// The entry's file is there and was not changed after the entry was written: its time is not later
/// (2 s for clocks and coarse file times), or what came later was an undo that left exactly these bytes
/// (a second clean-up of the same songs, taken back).
fn as_left(lib: &Library, e: &JournalEntry, newest: &HashMap<&RelPath, &JournalEntry>) -> bool {
  let Some(rel) = &e.path_after else {
    return false;
  };
  let modified = std::fs::metadata(lib.abs(rel))
    .and_then(|m| m.modified())
    .ok()
    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
    .and_then(|t| i64::try_from(t.as_millis()).ok());
  let Some(modified) = modified else {
    return false;
  };
  let by = |ts: i64| modified <= ts + 2000;
  let put_back = |n: &&JournalEntry| {
    n.source.starts_with("undo:") && n.file_hash_after.is_some() && n.file_hash_after == e.file_hash_after && by(n.ts)
  };
  by(e.ts) || newest.get(rel).is_some_and(put_back)
}

/// Whether the files of another device's clean-up are cleaned here too: the phone's sync compares sizes
/// and does not carry cleaned files, so the record can be here without them. Three of them are read, the
/// first, the one in the middle and the last; none that would have to be downloaded first.
fn cleaned_here(lib: &Library, left: &[&JournalEntry]) -> bool {
  let here: Vec<(PathBuf, &str)> = left
    .iter()
    .filter_map(|e| Some((lib.abs(e.path_after.as_ref()?), e.file_hash_after.as_deref()?)))
    .filter(|(abs, _)| !online_only(abs))
    .collect();
  let Some(last) = here.len().checked_sub(1) else {
    return false;
  };
  [0, last / 2, last]
    .iter()
    .all(|i| fs::file_hash(&here[*i].0).is_ok_and(|h| h == here[*i].1))
}
